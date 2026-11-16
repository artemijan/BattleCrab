# Plan — Salvation → Essence 10.1 Samurai Crow

Branch `essense-samurai-crow` moves the port from L2J Mobius **Salvation**
(protocol 140) to L2J Mobius **Essence 10.1 Samurai Crow** (protocol 542). It
was forked from `salvation` at `232231b4f`, and `salvation` is merged in
periodically.

**Spec:** `../gitlab/L2J_Mobius/L2J_Mobius_Essence_10.1_SamuraiCrow` (`java/` +
`dist/`), **as it is on disk**, uncommitted files included. There is no pinned
revision. Salvation stays useful for one thing: diffing *why* the port does
something before changing it.

| Appendix | Covers |
|---|---|
| [essence/protocol.md](essence/protocol.md) | Handshake/login, opcode shifts, every changed layout on the lobby → world path, implementation gates G0–G5 |
| [essence/engine.md](essence/engine.md) | Classes, formulas, skills, Essence systems, config loaders, removals and restorations |
| [essence/datapack.md](essence/datapack.md) | File inventory, the 8 loader format breaks, value churn, scripts, DB delta, config keys, swap recipe |

---

## The shape of the job

Essence is **not a superset of Salvation**. It drops the GoD layer (awakening,
Ertheia, Balthus, dual class, cap 110) and goes back to a Classic-style
four-tier tree with cap 99. On top of that it adds about 30 client-window
systems. This time the change is chronicle, not drift: 13.3k changed engine
lines plus 217 new files, against 6.2k lines of upstream drift since the
Salvation pin.

- **Same plumbing.** The game cipher, Blowfish keygen, RSA and the **entire
  login server** are byte-identical. There is no opcode obfuscation. Only
  `KeyPacket` gains 2 bytes and a server-type byte.
- **The protocol moves a lot.**
  - Server ex opcodes ≥ 0xB6 shift by +3; client ex opcodes shift by +2 or +3.
  - The item encoding, `UserInfo` (29 components), `CharSelectionInfo` and
    `ExUserInfoEquipSlot` (60 slots, artifacts 37–58) are rewritten.
  - HP values become `long`.
  - `CharInfo` becomes `ExCharInfo`.
- **The content is replaced.**
  - Only 4.6k of 20.5k data paths are shared.
  - Only 895 item, 2,038 skill and 40 NPC definitions are unchanged.
  - The class roster is 147, with only 95 shared ids. Samurai is 260–263.
  - Race ids 192–263 do not fit a TINYINT.
  - **Scripts have zero overlap.** All 311 quests run on the new
    `NewQuestData.xml` engine.
- **Some Salvation work is undone.**
  - The S8 class-quest chain is obsolete: class change is a UI packet.
  - CHA/LUC, Sayune and clan mastery are gone.
  - Things deleted in S9 come back: the Interlude recipe model, race village
    masters, clan reward and hunting points.

| Area | Effort |
|---|---|
| Protocol to a playable session (G0–G5) | 11–15 dev-days |
| Engine core: classes, stats, skills, class change, restorations | 55–70 dev-days |
| Core Essence systems that EnterWorld sends ungated | 50–60 dev-days |
| Optional systems (on by default / off by default) | 25–30 / 25–30 dev-days |
| Quests and content | Open-ended |

---

## Decisions

| # | Decision | Choice |
|---|---|---|
| D1 | Base branch | **`salvation`**. Same engine generation; S1–S10 work (config layout, ensoul, paperdoll 37, crit formulas, triggers, souls) carries over. |
| D2 | Spec | Essence folder as-is (user, 2026-11-01). |
| D3 | Salvation merges | **Periodic** (user, 2026-11-01). Files that Essence deletes stay deleted here; on a merge conflict over a removed system, keep the deletion. |
| D4 | Business-logic deviations | **None**: the Salvation D8 rule carries over. Essence ini defaults ship untouched; only the infrastructure keys stay Rust-side (SQLite URL, `Dashboard`/`Logging`/`Monitor`/`Security.ini`, `ipconfig.xml`, `hexid.txt`, internal status, `LoginHostname = *`). |
| D5 | Geodata | **Removed** (E0). The user supplies Essence geodata separately. The geodata-dependent tests stay red until then. |
| D6 | Client | The user has a p542 client that runs against the Java server (2026-11-01). Byte-level tests against the Java writers come first; the user confirms G0–G3 with the live client. The `_Classic` dat names in the tools already suit Essence. |
| D7 | Optional systems | Out of scope until the core is playable. "Optional" means config-gated in Java. The ones that ship **on** (relics, Aden lab, random craft, achievement box, prison, orc fortress) come before the ones that ship off. |
| D8 | Quests | **In scope, last milestone** (user, 2026-11-01). The `NewQuestData` engine and the 11 race tutorial quests land in E9, because the 1st class change requires one of them. Each of those needs its race's whole chain, so E9 takes the full race lines, Q10001–Q10164 (user, 2026-11-02). All other quests are E12. |
| D9 | Ported content Essence lacks | Delete it in the milestone that replaces it: the S8 class chain in E3, the Salvation quests and instances in E2. Don't keep dead modules compiling. |

---

## Milestones

Each milestone ends with `cargo nextest run` and `cargo clippy` green, except
for the suites it names as left red. Tests are re-baselined deliberately,
against Java-derived values, never by blanket `--accept`.

### E0 — Fork hygiene (½ day)
- [x] Branch `essense-samurai-crow` from `salvation`.
- [x] Remove `dist/game/data/geodata` (D5).
- [x] Appendices `docs/essence/*.md` and this plan.
- [x] README / SCOPE / `docs/README.md`: state that this branch tracks Essence and link this plan.

### E1 — Datapack swap, config layout, loader format fixes (≈1 week)
Gate: **the gameserver boots on the Essence dist with zero loader warnings and
zero missing-key warnings** (`config_boot_warnings`).
- Swap with the recipe in [datapack.md §8](essence/datapack.md#8-datapack-swap-procedure),
  then re-apply the Rust-owned infrastructure values.
- **Config:**
  - `ServerListType = Essence` (0x1000) in `parse_server_type`.
  - `AllowedProtocolRevisions = 542`.
  - Auto-play keys move from `Custom/AutoPlay.ini` to `General.ini`.
  - The renamed and remodelled keys: the level-gap drop keys in Rates,
    `MinutesBeforeJoinAClan`, `ExpertisePenalty`, Valakas, `AllowErtheia` and
    the 8 new race flags.
  - Drop the loaders of the 4 dead ini files.
  - Every new key without a consumer is listed in `essence/config-keys.md`
    with an owning milestone.
- **The 8 format breaks:**
  - `Recipes.xml` returns to the Interlude shape.
  - `Variations.xml` uses `itemGroup`.
  - `ensoulFees.xml` uses `stoneId`.
  - `hennaList.xml` has no `<classId>`, and an empty list means all classes.
  - The recursive multisell loader picks up `multisell/items/`.
  - `FourSepulchers.xml` is removed.
  - Spawns use a cron `respawnPattern`.
  - NPC `<lucky>` becomes `<fortune>`.
- The 31 new data files get loaders together with their systems, not up front.
- **Left red:** the data-driven goldens. Ids and values change; they are
  re-baselined in the milestone that owns each one. The register is
  [essence/red-tests.md](essence/red-tests.md).
- **Status:** done. The boot has zero loader and zero missing-key warnings
  apart from the three skill-parse warnings E7 owns. Spawns skip nothing.
  The config pins are re-baselined on the Essence ini.

### E2 — Database (1–2 days)
- One migration, `m2026110x_essence`:
  - 29 new tables;
  - 6 new columns: `characters.deaths`/`kills`, `clan_data.exp`,
    `castle.dynamicTreasury`, `heroes.legend_count` and
    `item_variations.option3`;
  - 3 widened columns;
  - class/race id columns widened beyond TINYINT.
- Seeds: the Giran and Goddard castles, the Orc Fortress, and the Essence
  grand-boss set (Zaken back, Queen Ant and Orfen moved, the 90+ bosses gone).
- Paperdoll: the artifact slots 37–58 are appended, so no `loc_data` remap.
- Regenerate the entities and extend `schema_parity`. Verify on SQLite and
  PostgreSQL.
- Delete the Salvation quest and instance modules that have no Essence
  counterpart (D9).
- **Status:** the schema is done in `m20261101_000001_essence`, verified
  up, re-up, down and up again on SQLite and PostgreSQL 16. The two
  `VARCHAR` widenings are applied on PostgreSQL only, because SQLite does not
  enforce the length. The class-id and HP columns needed no change: they are
  `INTEGER` on PostgreSQL and SQLite stores any integer in them.
  `underground_coliseum` is dropped. The Orc Fortress seed writes `owner` 0,
  because Java's row puts a timestamp there. The paperdoll needs no
  migration: slots 37–58 are new values in `items.loc_data`, not a remap.
  D9 is done for the 28 Salvation quests Essence lacks, along with Sailren
  (and its altar) and Dr. Chaos, the bosses Essence dropped. The engine tests
  that rode on Q623 now use a test-only collection quest. The five instances
  (Labyrinth of Belis, Harnak, Evil Incubator, Fortress of the Dead, Chamber
  of Prophecies) are left for E3: each one belongs to an S8 class-chain quest
  that E3 removes. The area AI Essence lacks (Primeval Isle, Pagan Temple,
  Beast Farm and others) is E12's.

### E3 — Classes, races, levels; Salvation removals (1–1½ weeks)
- **Roster and races:**
  - The 147-class table (Samurai 260–263, Death Knight, Sylph, Vanguard,
    Assassin, High Elf, Warg, Blood Rose).
  - Race SYLPH=30 and HIGH_ELF=31.
  - `CategoryType` down to 44 groups.
- **Character creation:**
  - 22 creatable bases.
  - The race comes from the template; the client's race int is ignored.
  - Essence face, hair and gender rules.
- **Levels:**
  - Cap 99/99 and the new experience table (with `trainingRate`).
  - `MaxSp` 1e8.
- **Templates:** no `baseCHA`/`baseLUC`, and the new spawn points.
- **Removals:**
  - The S8 class chain (Q10331, Q10360, Q10338, Q10341–6, Q10751–3,
    AwakeningMaster, Harnak).
  - The `SIXTH_CLASS_GROUP` checks, Sayune zones and CHA/LUC.
  - `DragonWeaponDefence`.
  - Dual class and ability points; subclass stays config-dead.
  - The plans for clan mastery and the clan shop.
- **Gate:** `e2e_create` creates every Essence starting class and enters the
  world (byte-level, pre-client).
- **Progress:**
  - Done: the S8 class chain, its five instances and Shadow Weapons. The
    shadow-item mana clock stays, because Essence's Java keeps it.
  - Done: the `SIXTH_CLASS_GROUP` checks and `DragonWeaponDefence`.
  - Done: CHA and LUC. The stats, the template and dye fields, and the
    `chaBonus` factor in the attack, defence, speed and max-vital finalizers
    are gone. The packets that still carry the two slots (`UserInfo`
    BASE_STATS, `GMViewCharacterInfo` and the four henna packets) write 0.
  - Done: the 147-class table (`class_names.rs`, with `isMage` from Essence's
    enum: the Samurai line is in `MAGE_GROUP` but is not a mage), `Race`
    gains `UNK_26`–`UNK_29`, `SYLPH` and `HIGH_ELF`. `CategoryType` needed no
    code: categories are keyed by name from `CategoryData.xml`, which E1
    already swapped for Essence's 44 groups.
  - Done: creation. The class table carries Java's race and parent, so a
    creatable class is a root class with a template (22 of them), and its
    race is the class's; the client's race int is read and dropped.
    `NewCharacter` offers Java's ten. Face 0–4, hair style ≤8 (male) or ≤11
    (female), and the per-family sex rules and `Allow<Family>` flags
    (`lobby::creation_allowed`). The gate, `e2e_create`'s
    `every_starting_class_creates_and_enters_the_world`, is green on all 22.
  - Done: levels. The cap is 99 (`MaximumPlayerLevel` defaults to 99, as in
    Java), the experience table carries each level's `trainingRate`
    (`ExperienceData::training_rate`, for the training camp in E11), and
    `MaxSp` 1e8 is the dist's `Player.ini`. `MaxSubclass` is capped at 3 as
    Java caps it. The templates and their spawn points needed no code.
  - **Dual class and ability points stay.** Essence's Java keeps the engine
    code and only the datapack lacks their skill trees, so the port keeps it
    too; the `UserInfo` ability byte is E4's. Clan mastery and the clan shop
    had nothing to remove.
- **Status:** done. The `e2e_create` gate is green. The one E3 red test left,
  `full_login_to_character_create`, passes creation and fails on the
  hand-worked UserInfo stats block, so it moved to E5.
  - **Sayune stays.** Essence's Java keeps `SayuneZone`, `SayuneData` and the
    fly-move packets, but comments out the Awakened check, so
    `FreeJumpsForAll` (False) is the only gate. The datapack ships no maps and
    no zones, so it is inert.

### E4 — Protocol 542 (2–3 weeks)
Follows [protocol.md §5](essence/protocol.md#5-implementation-order-gates-and-rust-file-map):
1. **G0 handshake:** the `KeyPacket` server-type byte plus 2 bytes; accept
   D0:0x24D and D0:0x106 before IN_GAME.
2. **G1 character list:** `CharSelectionInfo` with 60 paperdoll ints and the
   57-byte tail; the paperdoll gains artifact slots 37–58; the lobby ex
   renumbers.
3. **G2 enter world:**
   - `write_item_entry`: short mask and enchant, 3 augment ints, renumbered
     bits.
   - `UserInfo` with 29 components.
   - `ExUserInfoEquipSlot` with 60 slots.
   - `EtcStatusUpdate`, `ShortcutInit` (+`autoUse`) and `ExStorageMaxCount`.
   - The +3 shift of server ex opcodes, covering 35 consts and 14 literals.
   - Stubs for the ungated EnterWorld packets ([engine.md §4.1](essence/engine.md#41-what-enterworld-forces)).
   - Drop QuestList from the burst.
4. **G3 world and combat:**
   - `NpcInfo`/`SummonInfo` (long HP).
   - The `ExCharInfo` rewrite.
   - `StatusUpdate` id renumber, `MagicSkillUse`, the `Die` rewrite and the
     `CreatureSay` tail.
5. **G4 client reads:** shortcut registration, `Say2`, `RequestAcquireSkill`,
   multisell, the private stores, refine and crests; the remaining client ex
   renumbers.
6. **G5 long tail:**
   - The rest of the §3b packets.
   - Henna through the new-henna ex ops.
   - The SM and NpcString tables from Essence's `SystemMessageId.java`
     (7,070 ids), with the hand-kept `sm_ids` re-checked.
- **Gate:** enter world with a real p542 client (D6).
- **Progress:**
  - Done: G0. `KeyPacket` writes the server type (4 for Essence/Eva, 1 for
    Classic, else 0) and two zero bytes. `RequestBRVersion` (D0:0x24D),
    `EX_CLIENT_INI` (D0:0x106) and Essence's six null-handler IN_GAME reports
    are consumed silently.
  - Done: both ex opcode tables, mapped S id → Java packet class → E id
    rather than by the shift rule. 34 client ex consts and 35 server ex
    consts moved, plus 16 inline server literals (`enter_world.rs`, `trade.rs`,
    `clan.rs`, `olympiad.rs`); every result matches protocol.md §2c/§2d.
  - Done: G1. The paperdoll grows to 59 slots (the artifact book and 21
    artifact slots, `artifactbook`/`artifact` body parts) and `InventorySlot`
    to 60. Variations carry a third option, stored in `item_variations.option3`.
    `CharSelectionInfo` sends the server id, all 60 paperdoll ids, three
    weapon options, hero glow as 2 and the Essence tail; `CharSelected` sends
    260 for the Samurai line. `ExUserInfoEquipSlot` sends an 8-byte mask and
    26-byte blocks with three options.
  - Deferred: artifact equip rules. An artifact item goes to `Artifact1`; the
    book-gated multi-slot placement (Java `Inventory` artifact handling) is a
    feature for a later milestone. The refine flow that rolls option3 is G4.
  - Done: G2. `writeItem` is the Essence layout (short mask and enchant, the
    protocol-270 byte, short "locked", three options; SOUL_CRYSTAL is 0x08).
    UserInfo sends 30 blocks behind a 4-byte mask. EtcStatusUpdate,
    ShortcutInit/Register, ExStorageMaxCount and the PEACE compass code
    follow Essence. EnterWorld sends §4b's unconditional packets (ExEnterWorld,
    the coin counts, ExBrPremiumState, ExEnchantChallengePointInfo,
    ExOlympiadInfo, ExItemAnnounceSetting, ExCollectionInfo ×7,
    ExCollectionActiveEvent from `CollectionData.xml`, ExSubjugationSidebar,
    ItemDeletionInfo) and no QuestList; the olympiad window broadcasts
    ExOlympiadInfo when it opens and closes. The systems behind most of them
    (collections, purge, challenge points, ranking, elemental spirits, VIP,
    daily missions) are not ported, so they report what Java reports for a
    character with none. The weapon-bonus and artifact-slot stats wait on E5's
    stat keys; the shadow/light soul split waits on E7.
  - Done (G3, first part): StatusUpdate renumbers PVP_FLAG/CP and sends HP
    as `i64`; RelationChanged sends an `i64` relation; MyTargetSelected,
    NpcHtmlMessage and MagicSkillUse carry their Essence tails. `Die` is the
    Essence layout: an `i64` respawn-flag mask (village, clan hall, castle,
    outpost; Essence has no fortress or agathion flags), the feather delay
    and the payment block sent as "disabled". ExMagicAttackInfo uses the
    Essence ids, picks M_CRITICAL/P_CRITICAL/CRITICAL from the skill's magic
    type, and a blocked skill hit shows RESISTED.
  - Deferred to G5: `ExDamagePopUp` (FE:0x394), which Essence's
    `sendDamageMessage` sends on every hit, miss and immune target, along
    with that method's elemental-damage line. Resurrection by payment (the
    `Die` payment block) is an E9 item.
  - Done (G3, second part): DropItem and SpawnItem carry the Essence tails.
    CreatureSay appends the player-sender tail (clan-chat byte, rank tier,
    castle, the share slot, mentee, chat background) or one 0 byte. Ranking,
    mentoring, character styles and location sharing are not ported, so
    those fields read as none. NpcInfo and SummonInfo send 40 mask bits, a
    long relation and long HP, and SHOW_NAME. `BlueTeamAbnormalEffect` and
    `RedTeamAbnormalEffect` are read, and with both set, an NPC's team rides
    ABNORMALS rather than TEAM. The `AbnormalVisualEffect` table is
    regenerated from Essence (1,305 names; no shared id moved), because the
    team defaults name effects the Salvation table lacked. NpcInfo now writes
    VISUAL_STATE before ABNORMALS, as Java always has. The war relation bits
    take Essence's values (DECLARED 0x2000, MUTUAL 0x6000); the surveillance
    bit waits on the surveillance list (E9).
  - Done (G3, third part): `CharInfo` (0x31) is gone. Players are shown with
    `ExCharInfo` (FE:0x257): a cached block and a realtime block, six
    three-option variation slots, ten visual slots, `int` speeds, `float`
    multipliers, the AFK animation, the server id and the team effect. Rank
    is 0 until ranking is ported (E9). The visibility path now builds its
    view with `PlayerView::of_world`, like the broadcast path, so the water
    flag and AFK animation reach onlookers too.
  - Done: G3. Client 0x32 is Essence's null `PRIVATE_STORE_MANAGE_CANCEL`;
    attacks come only on 0x01. `MoveToward` (0x4A) steps one move speed
    along the heading through the same intention gates as a click, and
    `StopMoveToward` (0x33) sends MoveToLocation then StopMove.
  - Deferred: the cursor-key movement flag. Java's `MoveToLocation` mode 0
    and `MoveToward` set it, and `ValidatePosition` then trusts the client
    position and broadcasts ValidateLocation. The R `MoveToLocation` never
    read the movement mode, Salvation's included, so the keyboard path rides
    the ordinary position reconciliation until the live client (D6) shows
    whether it is needed.
  - Done (G4, reads): `RequestShortCutReg` reads the active byte and takes
    pages 0–25 with Essence's auto-play page gates (22/24 non-potion items,
    23 macros in slots 0 and 3 and potions elsewhere); delete takes 0–24.
    `Say2` reads the share-location byte, `RequestAcquireSkill` a short level
    and sub-level, `MultiSellChoose` three options. The private-store lists
    read option3, and the buy list its 5-byte and string tail; the sell list
    reads a string per line. Crests cap at 384 bytes; `RequestPledgeCrest`
    reads the clan id and crest id, `RequestAllyCrest` the server, crest,
    ally and clan ids, and both answers send the length twice. `RequestJoinAlly`
    names the clan, not an object. `RequestExAddEnchantScrollItem` reads only
    the scroll and opens the enchant request itself.
  - Deferred: the auto-use flag on a shortcut and `ExActivateAutoShortcut`
    (E9 auto-play); location sharing in chat (E9 shared teleport).
  - Done (G4, refine): `RequestRefine` reads the item, the stone and the
    event byte, and finds the fee item in the bag. A fee without adena is
    refused, which on this datapack rules out every gemstone stone. An
    augmented item can be refined again: the new roll replaces the old one,
    except that a cloak keeps an old option the new roll left empty and never
    gets a third. Old bonuses come off a worn item; as in Java, the new ones
    apply on the next equip. `ExVariationResult`,
    `ExPutIntensiveResultForVariationMake` and
    `ExPutItemResultForVariationCancel` use the Essence layouts. The gemstone
    confirm checks only the count.
  - Done (G5, first part): DeleteObject ends in 1. SendTradeRequest carries
    the sender's level. ExHeroList sends 0 crests, the server id and a 0
    byte. ExOlympiadMode is a byte (it was an int since the Salvation port)
    and the fighters now get BLUE/RED on entering the arena and NONE on
    leaving. ExEnchantSkillResult is inverted. ExRpItemLink starts with the
    owner's online flag and id. The party windows gain an int after the race.
    AskJoinPledge ends in `d 0, S ""`. `PledgeShowMemberListAll` follows
    Essence `sendAllTo`: one roster per sub-unit, then the main clan, with
    the alliance leader's names, live sex and race (1/1 offline) and the
    sponsor flag.
  - Deferred: the clan-member online status 2 (online past
    `AltClanMembersTimeForBonus`); member play time is not tracked.
  - Done (G5, second part): EnchantResult sends the crystal holder, an
    additional-item holder and the level, with Essence's values: a
    surviving item reports itself (count 1), a safe scroll SAFE_FAIL_02 and
    a blessed failure FAIL. MultiSellList writes three augment options, a 0
    after every item block and the chance ×1,000,000. The merchant buy rows
    use the Essence `writeItem` (they were still on the Salvation layout).
    The recipe windows carry the craft-rate block, and PetSummonInfo a short
    level, -1 before the transformation id, and the pet type (parsed from
    the pet files) with the evolve fields.
  - Deferred to E5: Essence `RequestEnchantItem` logic (cursed scrolls, the
    random-enchant chance, announce ranges from config, `ExItemAnnounce`,
    the crystallization destroy rewards that fill EnchantResult's
    additional holder), and the `CRAFT_RATE`/`CRAFTING_CRITICAL` stats the
    recipe windows report as 0. Enchant challenge points stay E9.
  - Done (G5, henna): four dye slots (2 at class level 1, 4 past it). Drawing
    and removing go through `RequestNewHennaEquip`/`Unequip`, which name a
    slot and pay in adena or L-Coin; 0x6F/0x72 are null handlers.
    `RequestNewHennaList` answers `NewHennaList` with the potential fields at
    their untouched values, and `RequestNewHennaUnequipInfo` previews a worn
    dye. A dye's `<skill>` grants (336 dyes) ride along while it is worn and
    are never stored. `removeHenna` refunds the cancel count and says "Pattern
    was deleted". The class-change drop goes through it too. HennaInfo writes
    `3 - empty slots`, HennaEquipList loses the class flag and duration,
    HennaRemoveList is empty, the previews use the previewed dye's own bonus,
    and GMHennaInfo writes one potential row per slot.
  - Ported as is: the draw gate accepts either currency and then charges the
    one the client named, ignoring a failed charge.
  - Deferred to E9: the dye potentials (enchant, compose, slot unlock, the
    daily counters and reset items).
  - Done (G5, third part): GMViewCharacterInfo writes the 60-slot paperdoll
    list it shares with CharSelectionInfo, 11 augment pairs by raw slot, 98
    reserved ints and the talisman count. Essence has no 38-slot default
    order any more. The warehouse deposit charges Java's fee: 30 adena per
    line into the personal warehouse, 100 L-Coin per line into any other.
    The fee was never ported before. The clan deposit window shows the L-Coin
    count. The pledge tree's `<item>` costs (adena, Clan Reputation tokens)
    are parsed, listed in AcquireSkillInfo and the acquirable list, and
    destroyed on learn under `LifeCrystalNeeded`. PledgeShowMemberListUpdate
    sends sex, race, the academy sponsor flag and the online byte, and zeroes
    the unit for an offline member.
  - Unchanged on the wire until `ReplaceSkillBySkill` lands (E7):
    `getReplacementSkill` in AcquireSkillInfo and ExEnchantSkillInfo.
  - Done (G5, last part): the SystemMessage table is regenerated from
    Essence's `SystemMessageId.java` (7072 messages; colours from the
    Classic dat). The port's two custom messages move from 7491/7492, which
    Essence uses, to 19001/19002, so the client dat needs the same entries.
    The hand-kept `sm_ids` are checked against Essence: the generic-text,
    ConfirmDlg, party-leader and command-channel ids moved, "joined a party"
    sends no name, the dissolution reminder names the clan and the instance
    refusal names the busy member. The NpcString ids the port uses already
    match Essence. ExDamagePopUp floats every landed hit to the attacker's
    side and the target (CRITICAL, SKILL_HIT or NORMAL_ATTACK, under the
    skill's `displayId`, which is now parsed) and IMMUNE on a blocked swing,
    for players, summons and cubics. The miss popups and the elemental lines
    stay unported: no caller passes a miss and no hit carries elemental
    damage. G5 is done.

### E5 — Stats and combat (2 weeks)
- 58 new Stat keys; finalizer changes (accuracy and evasion lose their DEX and
  level terms).
- Rewritten enchant and shot tables (blessed soulshot ×4).
- The `Formulas` deltas.
- The level-gap exp/SP rules, vitality at 3.5M (Sayha's Grace) and the
  limited-Sayha multiplier.
- Re-baseline `formula_parity` and the combat goldens from Essence Java.
  - Done (stats and finalizers): the Essence stat effects the datapack uses
    are parsed (shot resistances, area-of-effect damage and defence, physical
    skill crit defence, armor and weapon bonuses, static speeds, M.Atk from
    P.Atk, M.Crit from crit rate, the raised physical skill crit cap). The
    finalizers follow Essence: weapon bonus P./M.Atk with a weapon in hand, a
    fifth of the armor bonus per occupied slot, static speeds returned
    uncapped, the physical skill crit rate ×10, and accuracy and evasion
    without the DEX, WIT and level terms, for players and NPCs alike (an NPC
    template loads no base, so both start at 0). `NpcSpeedsWithoutStatBonus`
    drops the WIT bonus from an NPC's M.Atk speed. Not ported: the
    `ExSetStatusBonus` stat points the BaseStat finalizer adds (an E9 item),
    and `IgnoreReduceDamage`, `AccuracyBonus`, `WeaponAttackAngleBonus` and
    `ChargingSkillPower`, which have no consumer or no datapack use yet.
  - Done (enchant and shot tables): the Essence `IStatFunction` tables: P.Def
    and M.Def graded S/A/rest, M.Atk and P.Atk with S and A apart and B/C/D
    shared, flat per-level bonuses for Immortality weapons
    (`is_immortality_weapon` is parsed), and the Frost Lord term past +7. The
    shots bonus pays per enchant level by grade (D/C 0.4, B 0.7, A 1.4, S 1.6).
    `formula_parity`'s enchant and shot sweeps are re-transcribed from Essence.
    The `PISTOLS` weapon type and trait now parse and count as ranged in the
    enchant table; the pistol attack itself (Java's `doAttack` and ammunition
    branches, `Inventory` ammo slot) is not ported yet and is left with the
    Sylph class work in E7.
  - Done (`Formulas` deltas): the target's `SOULSHOT_RESISTANCE` comes off
    every soulshot multiplier (swings and the `PhysicalDamage` family) and
    `SPIRITSHOT_RESISTANCE` off the spiritshot (default 1 in `calcMagicDam`,
    0 in `calcManaDam`) and, as Java writes it, off a blow's soulshot. The AoE
    term (`AREA_OF_EFFECT_DAMAGE_MODIFY` less `_DEFENCE`, floored at 0.01,
    then `_DEFENCE_ADD` off the top) applies after the crit add in
    `calcMagicDam` and `PhysicalDamage`, gated on a bad skill whose rolled
    `getAffectLimit()` is positive. The skill's `<magicCriticalRate>` is
    parsed and scales the magic crit rate (`× (rate/100 + 1)`); the physical
    skill crit reads the target's `DEFENCE_PHYSICAL_SKILL_CRITICAL_RATE`/
    `_ADD`. `calcEffectSuccess` lets `activateRate −1` or above 99 through
    unrolled only when `traitMod > 0`, so a trait-immune target resists those
    too. The shield messages are `YOU_VE_BLOCKED_THE_ATTACK` (111) and, for a
    perfect block, `YOUR_EXCELLENT_SHIELD_DEFENSE_WAS_A_SUCCESS` (1281), sent
    from every `calcShldUse` site including the magic and physical skill
    paths that sent none before. The PvP bonus has no dragon defence (R never
    had it). `formula_parity` is re-transcribed for all of the above. Left
    for E7, because they live in effect handlers: `DEFENCE_IGNORE_REMOVAL`
    and `SHIELD_DEFENCE_IGNORE_REMOVAL`, `PhysicalDamage`'s
    `repeatCount`/`chanceToRepeat` (done in the param-drift batch), the
    light/shadow soul split,
    `DispelBySkillId` (`calcCancelSuccess(rate, caster, target)`) and
    `AbnormalTimeChangeBySkillId`, which `calcEffectAbnormalTime` reads (one
    skill, 47657). The elemental spirit crit and damage wait for the spirit
    system (E9).
  - Done (exp, SP and vitality): `calculateExpAndSp` pays the full reward up
    to 14 levels above the mob and nothing past it (no taper). The pool caps
    at 3 500 000. A kill costs `exp / VitalityConsumeByMob · gap` at every
    level (2250, no Salvation 1000-below-85 branch), at least 5 points below
    level 40 and 100 from 40 up, and a solo kill is free while
    `SAYHA_GRACE_SUPPORT_ENDTIME` runs. The exp bonus reads
    `getValue(VITALITY_EXP_RATE, RateVitalityExpMultiplier)` (the stat and its
    `VitalityExpRate` effect are parsed), and an empty pool earns
    `RateLimitedSayhaGraceExpMultiplier` while `LIMITED_SAYHA_GRACE_ENDTIME`
    runs. Kills drain through Java's one-argument setter (the gauge packet,
    plus the exhausted line at 0) instead of the announcing one, and the four
    notices are the Sayha's Grace messages. Not ported: the setters of the two
    end times (the `LimitedSayha` item handler and the `SayhaGraceSupport`
    effect, E7), `VITALITY_SKILLS`/`ExUserBoostStat`, the `InventoryUpdate` of
    `VITALITY_POINT_UP` items, and the reward hooks of systems that do not
    exist yet (clan hunting points, magic lamp, hunt pass, achievement box,
    attribute exp; E9).
- **Status:** done. Every Essence `Formulas` and finalizer change the
  datapack reaches is ported, and `formula_parity` sweeps the Essence
  transcriptions. What is left is in handlers and systems that later
  milestones own: pistols and ammunition (E7, with the Sylph), the skill
  handler drift (E7) and the `ExSetStatusBonus` stat points (E9).

### E6 — Class transfer (1 week)
- `ExRequestClassChange` 0x167, `ExRequestClassChangeVerifying` 0x168 and
  `ExClassChange` 0x2CB.
- `getNextClasses`, the level gates 18/38/76 and the hard-coded reward packs.
- The alarm listeners, the class-change coupon, `canUseEquipment` and the
  class point pools.
- **Gate:** a level-18 character changes class through the UI packet.
  - Done (the transfer window): `ExRequestClassChange` takes a next class of
    the current one (`getNextClasses`, from the skill-tree parents) at 18
    from the first group, 38 from the second and 76 from the third, moves
    the base class or the active subclass slot, and, with the tutorial on,
    gives the class's hard-coded 1st-transfer pack. Then the store, the
    `quest_fanfare_2` sound and, with the tutorial off, the alarm for a
    character already past the next gate. `ExRequestClassChangeVerifying`
    lights the button for the current class at 40 (second group) or 76
    (third), or, for a base class, once the race's tutorial quest is
    completed (those quests land in E10, so it stays dark until then). The
    `SecondClassChange`/`ThirdClassChange` alarms fire on level change and
    login. `setPlayerClass` now sends Essence's transfer line (the
    third-transfer message on a `level() == 3` class, 1308 otherwise) and
    takes off the `STAT_SKILL_*` buffs in Java's order.
    `Player.canUseEquipment` gates `UseItem` with the race and class rules
    (no shields for Death Knights, Sylphs, Vanguards, Assassins, Element
    Weavers or Samurai; no sigils for Divine Templars; pistols Sylph-only;
    rapiers not for Dwarves or Orcs; the Vanguard pole, Assassin dagger,
    Warg fist, Weaver two-handed blunt and Templar/Samurai one-handed sword;
    ancient swords Kamael-only). The class lines (`isDeathKnight` and the
    rest) are read from the base class's `*_ALL_CLASS` category in Java's
    `else if` order. Not ported: the elemental spirit upgrade on a
    second-group transfer (E9).
  - Done (class point pools): death, beast, assassination, light and wolf
    points with Java's caps (DP 500/700/1000 by Death Points 45352, BP from
    CON and the class tier, AP and LP 100 000, WP 1000). Each setter clamps
    and sends its `(max, cur)` gauge through `computeStatusUpdate`'s
    last-sent cache, so an unchanged gauge stays out of the packet; a moved
    maximum drags its current value in, the AP one sends `ExMax` first, and
    DP/BP updates are visible. Death points re-cast Devastating Mind (45300)
    at one level per 100. `EnterWorld` restores each line's pool from its
    variable (seed first, so the gauge always goes out; Assassins only from
    the third transfer), and logout writes it back. A hit on a monster or
    playable pays DP +2, BP +5 or WP +2 (not transformed); a third-transfer
    Assassin's killing blow pays AP +1000 (playable) or +5 (monster), and a
    kill under Brutality (87366) +10 000. A Blazing Beast with no BP left
    loses it and Paagrio's Grace on the next hit taken. The ASSASSIN_*_3
    transfer sets AP to 1. Left for E7: the `Modify*Points` effects and the
    `*PointsSkillCondition`s that spend the pools.
  - Done (class-change coupon): the `ClassChangeCoupon` handler (103209)
    checks `canCheckAction` (peace zone, not in combat, transformed, dead,
    immobilised or in a store, each with its line), arms the coupon in the
    variables and sends `ExClassChangeUiOpen` with the class history.
    `ExClassChange` (0x2CB) is `PlayerClassChange`: armed coupon, peace zone
    and coupon in the bag, or `ExClassChangeFail`. Then the four
    history/extraction cases (`CLASS_CHANGE_HISTORY_<class>` strings,
    commission paid once, rewards from `ClassChange/config.xml`, which now
    loads). Then the wipe (both hands, `disarmUnusableEquipment`, every
    skill with its shortcuts, clan skills), the new class, sex and race, the
    tree skills, the coupon spent, `ExAcquireSkillResult`, and the restart to
    character select (`RequestRestart`'s tail, now shared). High-grade skills
    exist only for the Cardinal (Tranquility/Eventide). Every other class's
    are its 4-star enchant-book skills, which need `SkillEnchantData` (E7),
    so until then those classes have none to extract or remember. The
    window's history is listed by class id, where Java uses its variable
    map's hash order.
- **Status:** done. The gate holds: a level-18 Fighter becomes a Warrior
  through `ExRequestClassChange`, with the Warrior pack, the transfer line
  and the fanfare (`class_change_tests`). Left for later milestones: the
  pool-spending effects and conditions and the 4-star high-grade skills
  (E7), the elemental spirit upgrade (E9), and the race tutorial quests the
  first-transfer verify waits on (E10).

### E7 — Skills (5–6 weeks)
- **Effects:** +91 and −12 handlers, plus param drift on the existing ones.
- **Souls:** light/shadow.
- **Conditions and targets:** the condition, target and affect deltas, and
  the `BALAKAS_SCOPE` → `VALAKAS_SCOPE` latent bug.
- **Enums:** regenerate `AbnormalType` and test it against Essence, not
  interlude_classic. (`AbnormalVisualEffect` was regenerated in E4 G3.)
- **Other systems:** ammunition skills, the new skill trees and the
  `SkillCaster` drift.
- **Star skill enchant:** `SkillEnchantData`, sub-levels 1001–1003 and the
  packets.
- **Census:** `coverage_census` re-denominated on the Essence dataset.
- Done (conditions, targets, class-point effects):
  - Census before: 148 effect names (322 learnable skills), 16 conditions,
    3 target types, 1 affect scope. After: 140 / 4 / 1 / 0.
  - Conditions: `OpNotAffectedBySkill`; `{Death,Assassination,Beast,Light,
    Wolf}Points` (assassination ×10000, `less` only where Java reads it);
    `HasVitalityPoints`, `NotFeared`, `OpInZone`; `CanAddMaxEntranceInzone`
    passes (Java `return true; // TODO`). Left: `OpSweeper` (recorded),
    `CanTakeFort` (orc fortress, E10). `OpHasRecallCreature` came with
    `RECALL_CREATURE` and `TeleportToSummon` in the recall batch below.
  - Targets: `PET` and `TARGET_OR_SELF` on both resolvers; `TARGET_OR_SELF`
    falls back to the caster, with Java's messages, and never refuses.
  - `BALAKAS_SCOPE` → `VALAKAS_SCOPE`.
  - Effects: `Modify{Death,Light,Wolf,Beast,Assassination}Points` and the
    instant `…PointsMax` variants. `ModifyBeastPointsMax` is a
    `BEAST_POINTS_ADD` pump that `calculateMaxBeastPoints` reads. Parity
    note: Java never runs instant effects on a passive, so the instant
    `…Max` effects on 87394 and 88453 do nothing, here as there.
  - Found for the soul batch: Essence `Physical/MagicalSoulDamage` spend
    momentum *charges* capped by `light/shadowSoulMaxConsume`, which no E
    skill sets, so in Java all 34 of those effects refuse.
- Done (light/shadow souls):
  - `SoulType`; Player keeps a light and a shadow pool, and EtcStatusUpdate
    writes both (shadow first). The ten-minute reset clears both.
  - Skills read `light/shadowSoulMaxConsume`; `soulMaxConsumeCount` is gone
    as in Java, so the 35 skills still declaring it spend nothing.
    `finishSkill` spends light then shadow.
  - Typed `SoulSaved`, `OpSoulMax`, `FocusSouls` and `SoulEating` (default
    LIGHT); each `SoulEating` passive is its own exp listener.
  - `increaseSouls`: nothing while transformed or under `KAMAEL_TRANSFORM`.
    A Kamael at 100 souls of a type with Light/Shadow Master (45178/45179)
    aborts the cast, pays 100 and casts 397/398 at the passive's level.
  - `Physical/MagicalSoulDamage`: light then shadow out of charges, refused
    when the two sum below 1. `SoulBlow` boosts once per type with a cap.
  - The soul tests patch Shining Edge to a light cap of 5 and arm an Essence
    rapier (97958); item 9209 is not in the Essence item data.
- Done (AbnormalType): the client-id table is regenerated from Essence's
  enum (707 constants, 302 real ids; the `SYNERGY_*` ids are now `-1`), and
  `abnormal_type_client_ids_match_java` reads the Essence Java tree instead
  of interlude_classic. It still skips when the tree is absent.
- Done (PvE raid damage): `PveRaid{PhysicalAttack,PhysicalSkill,MagicalSkill}
  DamageBonus` pump their `PVE_RAID_*_DAMAGE` stats into
  `calculatePvpPveBonus`. Java reads the raid pair only off a raid
  attacker, so on the ~60 learnable class passives that carry them they
  never move a player's damage, in Java as here.
- Done (shots and defence removal):
  - `ShotsBonus` pumps `SHOTS_BONUS` over the weapon-enchant base. Parity
    note: Java's `Heal`/`HpCpHeal` multiply by the raw value while the
    damage formulas read it `/ 100`, so a DIFF `ShotsBonus` of 20 makes a
    blessed-spiritshot heal ×4·21; ported as written. The ruby/sapphire
    jewel term waits on the jewels.
  - `DefenceIgnoreRemoval[_ADD]` / `ShieldDefenceIgnoreRemoval[_ADD]` in
    `PhysicalDamage`, `PhysicalSoulDamage` and `EnergyDamage` (not
    `PhysicalDamageHpLink`, as in Java). `pDefMod` is capped at 1 as Java's
    `min(1, …)` does. Parity note: `DefenceIgnoreRemoval` passes
    `negativePercent`, so its `45 PER` lands as ×0.55 and *deepens* what the
    bearer's defence ignores.
- Done (combat caps, range and reflects):
  - `SpeedLimit` adds to `MaxRunSpeed` (players) and `MaxRunSpeedSummon`;
    `AddMaxMagicCriticalRate` adds to the player `MaxMCritRate`.
  - `FatalBlowRateDefence` (`BLOW_RATE_DEFENCE`, read off the target)
    joins the `calcBlowSuccess` product.
  - `SkillBonusRange` (`MAGIC_ATTACK_RANGE`) extends a positive cast range
    in the `castSkill` gate and the walk-to-cast. The shift-click refusal
    and the NPC checks read the raw range, as in Java.
  - `DamageShieldResist` comes off the target's reflect percent, read off
    the attacker. `ReflectMagic` (Shield Deflect Magic) sends a magic
    skill's damage back at its caster through `reduceCurrentHp` with the
    reflect flag; the target takes nothing.
  - `MpShield` (Arcane Shield 1556 and the class shields) in
    `PlayerStatus.reduceHp`. Parity note: Java charges MP the hit *minus*
    the shield's share, so a 60 % shield spends MP on 40 % of the damage
    and HP takes none; MP running out stops 1556 and HP takes the shortfall.
  - `TransferDamageToPlayer` (Shelter 47310) links the effected playable
    to the player who cast it; `reduceHp` sends the share to that party
    mate, CP first against a playable attacker, the rest split by the
    caster's mates in range. The servitor side (`SummonStatus`) came with
    the recall batch below. Shield of Faith 528 links its caster to itself,
    which `reduceHp` ignores, as in Java.
- Done (exp and sp bonuses):
  - `ExpModify` / `SpModify` pump `BONUS_EXP` / `BONUS_SP` into their own
    `get{Exp,Sp}BonusMultiplier`, which `MaxExpBonus` / `MaxSpBonus` clamp
    when positive. Neither effect on this dist sets `minLevel`/`maxLevel`.
    `ExUserBoostStat` and its counters are not ported.
  - `ExpModifyPet` scales the pet's exp off the **pet's** stat, as
    `PetStat.addExpAndSp` reads it. Its owner-worn carriers (Guardian Ring,
    the pendants) therefore never reach it, in Java as here.
  - `AdditionalPotionHp[Per]` are pumped but read by nothing: Java shows
    them only in `ExUserViewInfoParameter`. `ResurrectionFeeModifier` is read
    by the paid resurrection (E9.14).
- Done (`ReplaceSkillBySkill`, `game_loop::skills::replace`): a buff's
  `onStart` or a passive's `pump` swaps the known original for the
  replacement (at the known level, or the skill's highest when past it, as
  `SkillData.getSkill` falls back), and `onExit` swaps back. `SkillList`
  writes the original's id, `RequestMagicSkillUse` redirects it, the save
  writes the original's row, auto-learn skips a swapped-out id, and the
  auto-use lists follow the swap. Players only.
  - Parity note: Master of Combat 430/3 replaces itself with 88638. Java's
    `removeSkill` of the original runs that passive's own `onExit`, which
    restores 430 at 88638's level (1) and drops 88638, so an Orc ends up
    with Master of Combat 1. Ported as written.
  - The rest came with the carry-over batch below.
- Done (`TriggerSkillBySkill`, `TriggerSkillBySkillDamage`): both ride
  the existing listener passes. `BySkill` hears the finished cast with the
  magic-type triggers (its `castSkillId`/`castSkillLevel` match, no
  `CommonSkill` filter, `replace` unconditional); `BySkillDamage` hears the
  damage dealt with the damage triggers (the hit's skill must be its
  `attackSkillId`; `targetType` defaults to `TARGET`, no ladder).
- Done (`TriggerSkillByKill`, `TriggerSkillByAvoid`): `ByKill` hears
  `OnCreatureKilled` on the raw killer in `npc_do_die` / `player_do_die`,
  right after the death listeners (always rolls; `victimType` adds `Player`
  to the instance types; casts on the killer or, with `isToTarget`, the
  victim). `ByAvoid` hears an auto-attack miss in `handle_attack_hit`: the
  target handler runs from the dodger with the attacker selected, the
  *attacker* casts, and `skillLevelScaleTo` steps the held copy with no
  disabled check or replace.
- Done (`TriggerSkillByDualRange`): `start_casting` hands a carrier over
  past its consumes and cast broadcast (Java's "tempfix" `DUAL_RANGE` scan in
  `startCasting`), and the instant also runs from a `triggerCast`. The close
  or range skill (3D distance under `distance`), at the carrier's level and
  sub-level with `adjustLevel`, goes through the new `use_magic_skill` (the
  `useMagic` half past the known-skill lookup), forced, without moving when its
  cast range is over 600. As in Java, the carrier's other effects never land.
  Left over: a queued or walk-to-cast handover keeps only the id, so it is
  dropped on replay; NPC carriers (Java aborts their cast) are not ported.
- Done (`ComboSkill`, `TriggerSkill`): both instants. `ComboSkill` follows
  up on a target under its check skill (`DUAL`) or both (`TRIPLE`; any other
  mode checks nothing), rolls `>= chance`, and shares `CallSkill`'s
  `hitTime` tail (shown, then cast once it has played out). `TriggerSkill`
  (player effectors only) requires the possibly level-adjusted skill to exist
  and its `targetType` to resolve, then casts the plain skill on the effected,
  as Java does.
- Done (`TriggerSkillByTargetType`, `TriggerSkillWithDelay`): instants.
  `ByTargetType` casts the enemy skill on an effected the player may attack
  and the ally skill otherwise. `WithDelay` schedules each skill on the
  `CallSkill` timer at the running total of its delays. As in Java, one delay
  applies to every skill, a malformed list fails the effect, and a delay list
  shorter than the skill list stops early.
- Done (`TriggerSkillByHpPercent`): hears the player HP changes through
  `refresh_on_hp_change` (hits, heals, HP restores, regen), after a cheap
  check that skips anyone not carrying the effect. Inside the band it casts
  the skill on the bearer unless it is already up; outside, it removes it.
  Parity gap: Java checks `isAffectedBySkillId` / `isNotAffectedBySkillId`
  once, at `onStart`, but passives here have no start event, so the gates are
  checked on every change (keeping Java's typo that loops the affected list).
- Done (`StatUp`): 908 skill and 50 augment-option effects add flat
  `STAT_STR` … `STAT_MEN` (one stat or a `,` list, `<mode>` ignored as in Java).
  `BaseStats` now keeps the composed values (template, hennas, armor sets),
  and its public fields are the `BaseStatFinalizer` result, `mul × base +
  add` validated to 1..200. That result is re-derived on every modifier
  rebuild (`apply_buff` / `remove_buff` / `rebuild_modifiers`) and on every
  recompose, so every consumer (P.Atk, HP, regen, cast speed, `UserInfo`)
  reads the buffed values. With no `STAT_*` modifier the composed values
  stand unclamped. The Territory Benefaction skills leave the out-of-scope
  list. Still not ported: `ExSetStatusBonus` stat points (E9), and a class
  change does not recompose the template part (pre-existing).
- Done (`TriggerSkillByStat`, `TriggerSkillByMaxHp`): a new delayed pass,
  `stats::stat_pump`, stands in for `recalculateStats`' 50 ms task. Every
  recompute path requests it (`with_stat_ctx`, `recalculate_player_stats`,
  equip, henna, level change, enter-world), a pending mark folds repeat
  requests into one, and the run pumps the started carriers. `ByStat` casts
  its band's level unless that level is already up; the carrier's exit
  (passive removed or buff ended) removes the skill. It reads the dist's
  stats: the six base stats, max HP, P.Def and M.Def. Parity gap:
  `ByMaxHp` is checked on every recompute, where Java checks it once, 100 ms
  after the passive starts, because passives here have no start event.
  `TriggerSkillByCombatPower` waits on Combat Power (its own milestone).
- Done (`DispelBySkillId`, `AbnormalTimeChangeBySkillId`): `DispelBySkillId`
  is an instant that, unless the target is dead, ends one skill's buff
  (`stopSkillEffects(REMOVED, id)`). Below 100 `rate` it rolls
  `calcCancelSuccess(rate, caster, target)` and, as Java has it, keeps the
  buff when the roll succeeds; no dist carrier sets `rate`.
  `AbnormalTimeChangeBySkillId` builds to nothing: its only carrier, 47657
  Blade Assault, is A1 with no abnormal time, so Java never runs its
  `onStart` and `calcEffectAbnormalTime` never sees a modifier. The same
  skill's `ReuseSkillById` is unported (not an E-only handler).
- Done (recall creature, `SummonNpc` params, `SummonStatus` transfer):
  - `SummonNpc` reads Essence's `randomOffset`, `singleInstance`,
    `summonOnTarget`, `skillDelay` and `skills`, and spawns one NPC however
    big `npcCount` is, as Java does. The effector is the summoner: it is
    mount- and observer-gated, and its position is the default spawn
    point. `skills` arms Java's `skillTask` on the spawned NPC. It first
    runs after 1 s, then every `skillDelay`. Each run casts each listed
    skill on every player within 300 who lacks the buff or has under
    `abnormalTime - 60` s of it left.
  - The player keeps a recall creature. The `EffectPoint` branch sets it
    and its despawn clears it. The plain branch sets it only without a
    despawn delay. The `Servitor` branch (the Elemental Globe 17003/17004)
    is recall-only, the user's choice: an `ExtraServitors` entry beside
    the single servitor slot, with no servitor AI or owner pet UI. The
    Globe can't move and is unattackable and untargetable. Like Java, the
    Globe's 16/20 s timer clears the recall creature even when a newer
    Globe replaced it, and so does any `Servitor.unSummon`.
  - `RECALL_CREATURE` (both resolvers), `OpHasRecallCreature` and
    `TeleportToSummon` (Elemental Speed 88281). The caster dashes 25
    behind the recall creature, or else the first servitor or the
    `summonId` servitors. Nothing happens at `distance` or more.
    `teleport_to_target` shares the dash, which now arms `blinkActive` on
    a player mover.
  - `SummonStatus.reduceHp`: a servitor or pet under Shelter sends its
    share to a party mate, or with no party to its owner. NPCs keep no
    modifier map, so the share is folded from the summon's buffs
    (`npc_stat_value`). The duel-interrupt line is not ported.
  - Dead in Java and not ported: `Decoy` (its NPCs aren't on this dist),
    `aggressive`, and `isSummonSpawn` (plain branch only; its one carrier,
    Mystic Freeze, summons an `EffectPoint`).
- Done (param drift on `PhysicalDamage`, `CallSkill`, `KnockBack`):
  - `PhysicalDamage` `repeatCount`/`chanceToRepeat` (123 and 2 carriers):
    one defence and shield roll, then each hit rolls its own crit and
    damage. Past the first, a repeat needs `Rnd.get(100) <
    chanceToRepeat` when that is set. The removal stats were already in.
  - `CallSkill` reads `skillSubLevel` (11 carriers, the Dance/Song +100x
    routes), `isAffectedBySkillId` (18), and the carrier-less
    `targetCheckSkillId[Level]`, `isNotAffectedBySkillId` and
    `checkAbnormalType`. Java's not-affected loop walks the affected list;
    that is ported as written. The delayed `CallSkillCast` now carries the
    sub-level, which `ComboSkill`'s delayed casts also lost before.
  - `KnockBack` reads `speed` (39 carriers), `delay`, `animationSpeed`
    and `chance`. Essence's `FlyToLocation` always ends with speed, delay
    and animation speed; every Rust sender wrote 12 bytes short until now.
    Knock-backs skip the dead, the immobilized and the invulnerable. An
    instant push holds its victim for `max(300, delay + animationSpeed +
    200)` ms, which fixes Salvation's never-cleared set, and a knock-down
    still holds it until the debuff ends. `canStart` keeps a knock-down's
    `BLOCK_ACTIONS` off a raid.
- Done (star skill enchant, first part):
  - `SkillEnchantData` loads (117 skills, 5 stars, the odds, the charge
    items per star). Every `ReplaceSkillBySkill` pair registers its
    replacement at boot, as Java's effect constructor does. `SkillList`
    writes `CanEnchant` from it.
  - `RequestExEnchantSkill` (0x0F) is Essence's: a flat 1000000 adena, the
    star table's odds (`Rnd.get(100) <= chance`), and the star's exp pool.
    A success empties the pool. A failure sets it to `90000 × tries`, or
    empties it past 900000. The exp never feeds the roll. The step check
    only runs from +1 on, the class gate is gone, and the skill is read
    through its replacement. Success keeps the running cooldown, since
    Java carries the timestamp over to the new sub-level.
  - `RequestExSkillEnchantInfo` (0x273) and `RequestExSkillEnchantCharge`
    (0x274) with `ExSkillEnchantInfo`/`Charge`. The charge fee is the last
    accepted item's count × the star fee, and the exp is credited even if
    the destroy fails; both are ported as written. `RequestExEnchantSkillInfo`
    reads through the replacement and drops its class gate.
  - Shortcuts carry no sub-level yet, so `updateShortcuts` only rewrites
    the level.
- Done (star skill enchant, second part):
  - `RequestExtractSkillEnchant` (0x2AE) turns a +1/+2/+3 into its
    guaranteed coupon (100678–100680) for 35280 / 97020 / 308600 L-Coins and
    3000000 adena. `RequestSkillEnchantConfirm` (0x2AF) spends one for
    15120 / 41580 / 132300 L-Coins and 1/2/3 million adena. Both swap the
    skill as Java's `removeSkill` + `addSkill` do, re-pumping the passives.
  - Ported as written: the commission item is whatever id the client sends.
    An unknown sub-level extracts for one adena at the +3 price. An unknown
    coupon resets the skill to +0 at the +3 price. The confirm pays its
    adena even when the destroys fail.
  - Class-change coupon: any class but the Cardinal now has a high-grade
    skill. It is the highest-level known skill whose tree entry needs a
    4-star book (a star-4 enchant item worth at least 300000 exp), and the
    new class's `learnSkills` strips those. This closes the E5 gap.
- Done (`StatAddForLevel`, `StatAddForMp`, `StatAddForStat`,
  `ReuseSkillById`):
  - The three stat effects parse into flat adds with a `PumpGate`.
    `ForLevel` makes one per listed level (Extended Life, the Aden and
    boss weapon passives). `ForMp` is a max-MP line (Mana Gain and Higher
    Mana Gain, Mystic Power Mastery). `ForStat` is a band on another stat
    (Power of Intelligence, passive and A5). `ForLevel` and `ForStat`
    refuse a non-DIFF `<mode>`, as Java's constructors do.
  - `rebuild_modifiers` folds the ungated and level-gated adds, finalizes,
    then folds the `delayPump` ones (`ForMp`, `ForStat`) against those
    finished stats. That is Java's order. A passive landing beside a gated
    one now takes the full rebuild too, since a delayed gate reads what it
    moves.
  - The 50 ms stat pump refolds gated carriers before clearing its mark.
    That covers a gate flipping without a buff change, such as a level-up.
    It sends `UserInfo` only when the maps moved.
  - NPCs honour a level gate against the template level and leave the
    delayed ones out, since they keep no modifier map to read.
  - `Stat::from_xml` now maps every `<stat>` name these effects and
    `TriggerSkillByStat` use; the trigger's private table is gone.
  - `ReuseSkillById` (Shadow Step: Assault, Blade Assault, Clear Movements,
    Impending Death Whisper, Embodiment) cuts the caster's running cooldown
    on a known skill by `amount` ms. At 0 it clears that cooldown and any
    `disableSkill` lock. Either way it sends `SkillCoolTime`.
- Done (`AdditionalPhysicalDamage`, `MagicalDamageByAbnormalSlot`,
  `CallRandomSkill`, `PullBack`):
  - `AdditionalPhysicalDamage` wraps a `PhysicalDamage`. After its skill
    evasion it does nothing from a player under `SEAL_OF_DAMAGE`, then lands
    on a `chance`% roll. NPC AI files it as an attack skill.
  - `MagicalDamageByAbnormalSlot` is the bare `calcMagicDam` hit, without
    `MagicalDamage`'s debuff and race terms. It lands only on a target
    carrying one of its abnormal types. An `amount` param drops the effect,
    as Java's constructor throws on it.
  - `CallRandomSkill` trigger-casts one `(id, level)` from its list, picked
    by `Rnd.get(size)`. A list that fails to parse, or is empty, drops the
    effect.
  - `PullBack` lands the victim on the effector, 20 above it, behind
    `calcProbability(100)`. It sends a timed `FlyToLocation` (`delay`
    defaults to `speed`, `type` to `WARP_FORWARD`). The `ValidateLocation`
    skips the victim, and the victim's intention is left alone. Raids, town
    NPCs and debuff-blocked creatures stay put; `KnockBack` now shares that
    raid and town NPC check.
- Done (`ServitorShare`):
  - Servitor Share (1557, 45054) lands on the owner as an `ABILITY_CHANGE`
    buff that leaves the owner's own stats alone. Each summon recompute folds
    that buff's effects in, with every `ServitorShare` stat as a flat add of
    `owner.getValue(stat) × percent / 100`.
  - The servitors recompute whenever the owner's stat pump runs while the
    buff is up (`PlayerStat.onRecalculateStats`), and once more when it
    ends (`onExit`). A pet takes the share only on its own recomputes, as in
    Java.
  - `getValue(stat)` is one helper now (`helpers::get_value`): the cached
    final value of a finalized stat, otherwise the base-less `mul × add`.
    `TriggerSkillByStat` reads it too.
  - Unicorn's Training and Potential (88245, 88246) are player passives. Their
    `ServitorShare` never pumps, since `canPump` wants a summon.
- Done (`Plunder`, `StealAbnormal`, `UnsummonCubic`):
  - `Plunder` (Spoil Crush, Trophy Thief) is Spoil and Sweeper at once on a
    live monster, behind Spoil's `calcMagicSuccess`. `setPlundered` rolls the
    spoil table now and marks the mob, so its death rolls no second sweep.
    Short of the slots or the weight, the loot stays on the mob with no
    message. A spoiled mob answers "already robbed" (sm 3712). It shares
    Spoil's success roll and Sweeper's capacity check and hand-out.
  - `StealAbnormal` (Soul Steal, Buff Thief, Soul Snatch) works only on
    another player. It takes `calcCancelStealEffects`' picks, now one helper
    shared with `DispelByCategory`, and re-lands them on the caster with their
    remaining time, without a landing roll. The `STAT_SKILL` family,
    `CHANGEBODY` and `BUFF_SPECIAL_CLASS` are picked but stay put.
  - The shared pick follows Java on `max`. It checks the count after adding,
    so `max` 0 still takes one. A negative `max` throws in `new ArrayList`,
    so the two `-1` talismans (3282, 3288) take nothing; the port's cast
    turned `-1` into "no limit".
  - `UnsummonCubic` drops one cubic, or every cubic at -1. The two cubic
    buffs fire it from `<endEffects>` when they end.
- Done (`Hide`, `Detection`):
  - `Hide` (922, Panther Hide, Seclusion) sets Java's `setInvisible`, the same
    flag as the GM `//hide` (`AdminFlags.hidden`). Both now go through one
    `visibility::set_invisible`.
  - On start, every creature that had the hider targeted lets go. A monster
    hating them clears its aggro and calms, and each one aborts its swing and
    cast.
  - On exit the hider becomes visible again, unless they are spectating.
  - Java's "idle if the saved next intention is ATTACK" can't fire: the
    port's queue holds only moves, skills and item uses.
  - `Detection` (933, 45190) strips `HIDE` off an invisible player outside
    the caster's party, clan and alliance. Its `INVISIBLE` affect object was
    already ported.
  - The party arm of `Player.isVisibleFor` is still not modelled: a hidden
    player's own party doesn't see them, which matters now that players can
    hide.
- Done (`SummonGuardian`, `UnsummonGuardiansOnExit`, `DuelistFury`):
  - Guardians are the Elemental Unicorn (17000–17002) and the Lord Knight's
    Guardian (34205–34207), in `skills::guardian`. Each one sits in the
    owner's `SummonedNpcs` with `SummonerRef` and a `Guardian` marker.
  - On spawn it gets full HP/MP, joins the owner's instance, copies the
    owner's harmless buffs and follows the owner. (The copies' full time and
    the owner's passives came with the Shadow batch below.)
    `singleInstance` deletes every summoned NPC, whatever its id.
  - The 1 s attack task (`thinkCombat`) deletes the guardian once its owner
    is gone. Past 400 it drops its fight and follows again. Java remembers the
    owner's target and never uses it, and while that is set only the leash
    makes it follow, so the port does the same.
  - The AI (`think_guardian`): the follow is Java's FOLLOW intention, which
    `AttackableAI` doesn't think about. A hit puts it in the attack loop. Out
    of a fight only hate acts: it isn't aggressive and has no spawn.
  - It is auto-attackable as its owner is, and may attack any NPC. Its blows
    hit CP even where a hit would skip it. It takes the owner's
    `ABILITY_CHANGE` share (88291's 5% `ServitorShare`). It follows the owner
    through a teleport. `CanSummon` refuses while one is out.
  - `storeGuardians` runs before every save and writes only a non-empty
    list, so an older list survives. `restoreGuardians` brings them back at
    enter-world for 20 minutes, then resends the skill list 3 s later.
  - `UnsummonGuardiansOnExit` deletes the bearer's guardians when the summon
    buff ends.
  - Not modelled:
    - `onSpawn`'s `addSkill` of the owner's passives (an NPC has no passive
      list to take them).
    - The summon animation.
    - `isClone` (unused on this dist).
    - The guardian-attacker duel leg of `Player.isAutoAttackable`.
  - `DuelistFury` never starts: its carriers (Flame/Frost Grip) list it in
    `<selfEffects>` of an A1 skill, so it parses to nothing.
- Done (`AssistOwnerCast`, `AssistOwnerAttack`):
  - Both are listeners on the bearer (88294–88296's buff, Summoner's Attack
    Mastery 47918, Lord Knight 87884). Like `TriggerSkillBySkill` they are
    found on the bearer's started skills when the event comes. They command
    the bearer's servitors and summoned NPCs of the listed ids that aren't
    disabled.
  - `AssistOwnerCast` hears the owner's cast of `castSkillId` at
    `checkUseConditions`, after the busy queue and before the MP and item
    checks, so a refused cast still counts. It fires at the finished cast
    with `onFinishCast`, which nothing on this dist sets.
  - Each summon targets the owner's target and casts the listed skills
    1250·i + 50 ms apart. A harmful one first sets the attack intention.
  - `AssistOwnerAttack` hears each landed owner swing (`onHitTarget`). A
    servitor is ordered to attack; a summoned NPC swings at once (Java's
    move toward the target is stopped by the swing itself).
  - Java never removes the `AssistOwnerAttack` listener, so it outlives the
    effect and stacks with each restart. Here it lasts as long as the
    effect.
  - `Guardian` joins `is_attackable_class` (Java's `Guardian extends
    Attackable`). It keeps the one exemption Java gives it: it casts while
    moving.
- Done (`Disarm`, `DisarmShield`, `CpHealOverTime`):
  - `Disarm` (Disarm 51247, Artful Disarm, Weapon Break and 9 more files)
    takes a player's right-hand weapon off with no message. It remembers the
    weapon, and a later disarm overwrites it, like Java's static map. When the
    buff ends the weapon goes back on if it is still in the bag.
  - Its new `DISARMED` flag feeds `UseItem`'s hand-slot guard, which is now
    ported whole (`isMounted() || isDisarmed()`). The guard refuses any
    weapon or shield, on or off, with "you do not meet the required
    condition".
  - `DisarmShield` (Mortal Piercing 47357, chance 30) works on a player
    behind `calcProbability`. It is Java's `disarmShield`: the shield comes
    off with the unequip message and the swing aborts. It shares the slot
    unequip with the mount's `disarm_hands`.
  - `CpHealOverTime` (Pa'agrio's Touch 45446) is the HP regeneration on CP,
    up to `MaxRecoverableCp`. A drain floors at 1, and an `amount` param
    drops the effect, as Java's throw does. The potion bonus has no item
    carrier on this dist.
- Done (`CallSkillByEnemyRace`, `PullToTarget`, `CallSkillByKill`):
  - `CallSkillByEnemyRace` (Constraint 87381, Shillien's Curse 3045550)
    runs `callSkill` for the leg listed under the effected's race, over that
    skill's own affected targets. `callSkill`'s option-proc, activate and
    consequence loop is now one helper, shared with the cast finish. The
    raid curse, raid heal/buff block, raid flagging and `onSkillSee` scan
    are left out: none of them reach these `SINGLE` debuffs.
  - `PullToTarget` (Rose Thorns 88587) pulls every creature within the
    radius (3D, same instance) of the effected onto it, at 20 above the geo
    height there. The effected, the effector, raids, town NPCs and
    debuff-blocked creatures stay put. It shares the refusal and landing
    with `PullBack`.
  - `CallSkillByKill` parses to nothing. Its listener starts in `onStart`,
    and its one carrier, Assassination 87307, is `A1`, whose `<effects>`
    never start.
- Done (`AbsorbDamage`, `CheatDeath`, `Distrust`):
  - `AbsorbDamage` (Pa'agrio's Barrier, Phoenix Shield, Protection: Barrier
    and 15 more, all `DIFF`) is the damage shield. Its pool is `damage` plus
    the caster's max HP × `casterHpMod` %. The pool and the hit count live
    per creature and every shield on the bearer shares them, as Java's static
    maps do.
    - Each listener sees the event's damage and the last one's override
      wins. The shield ends when the pool runs dry, or on the hit past
      `hits`, which it still soaks (Java's order). DoT ticks pass through.
      `PER` is ported too.
    - `fire_damage_events` now returns the override. The player and NPC
      damage paths take it ahead of the damage-taken stats.
  - `CheatDeath` (Born to Die 45349, a passive) is asked before a lethal
    blow to a player, unless they are under `BLOCK_RESURRECTION` or
    `RESIST_CHEAT_DEATH`. HP is left as it was, the pools are set (1/1/1)
    and Reviving After Death and Forbidden to Die are trigger-cast.
    - Java's listener is async; here it runs at once, before the status
      update goes out.
    - It is asked before the duel's lethal cap, as in Java.
    - The percent legs keep Java's integer division. The MP one reads the
      plain max, since the port has no `MaxRecoverableMp`.
  - A skill with no `<effect>` but an abnormal type now lands as a bare
    abnormal, as Java's `applyEffects` adds its `BuffInfo` regardless (387 on
    this dist; Forbidden to Die's 300 s `BLOCK_RESURRECTION` is the cheat
    cooldown).
  - `Distrust` parses to nothing. Its work is in `onStart`, and its one
    carrier, Madness 1105, is `A1`, whose `<effects>` never start.
- Done (`AbnormalTimeChange`, `Faceoff`, `ServitorShareSkills`):
  - `AbnormalTimeChange` (Nature Spirit 87751) resets the duration of the
    effected's dispellable effects, limited to the listed slots when there
    are any. `DIFF` adds `time` to the whole seconds left; `DEBUFF`
    restarts each debuff at its full duration. Permanent effects are left
    alone, and the icons are refreshed.
    - `ActiveBuff` now keeps the duration it landed with (Java's
      `_abnormalTime`), which `DEBUFF` needs.
    - Rainbow Dispersion's and Dreams Come True's `mode PER` throws in
      Java's constructor, so their effect is dropped.
  - `Faceoff` (Flame/Frost/Lightning Grip) sets the new `FACEOFF` flag. A
    gripped player takes no one else's `Heal` or `ManaHealByLevel`.
    `HpCpHeal` isn't ported, and the `DUELIST_FURY` legs wait on Duelist
    Fury.
  - `ServitorShareSkills` (Powerful Servitor Share 45054) lends the
    servitors whichever of the 12 jewel passives the in-game owner has
    running, and takes them back when the buff ends.
    - A servitor's `SharedPassives` are folded into its recompute as stat
      pumps, and their defence traits are merged.
    - As in Java, a servitor summoned later gets nothing.
- Done (`SummonShadow`, `ShadowBlast`; Shadow NPCs):
  - `SummonShadow` (Summon Shadow 87454, called by the Assassin skills)
    leaves a `Shadow` decoy (15995) at the player for 10 s.
    - It needs a non-mounted player with fewer than 3 summoned NPCs, and
      first deletes a summoned NPC of the same id.
    - The shadow can't be targeted or attacked, may hit any NPC, and stays
      put. Every 2 s it goes idle, targets itself and casts Blind Shadow
      Strike (87452) round itself (`ShadowCast` task).
    - Its hits report to the owner through the summon damage line (Java's
      `C1_HAS_DEALT_S3_DAMAGE_TO_C2` is id 2261).
  - `ShadowBlast` (Shadow Blast 87155): the first of the player's shadows
    with anyone in reach of 87453 stops casting, trigger-casts it on itself
    and is gone.
  - The guardian's and the shadow's `onSpawn` now share
    `copy_summoner_effects`. They copy the owner's continuous non-harmful
    buffs for the full time those landed with, and take the owner's
    running passives into `SharedPassives`. This closes the guardian's two
    noted gaps (the skill's own time, and no passives).
  - Not modelled: the summon animation, the owner's PvP flag and team on
    the shadow, and the "has received damage" line, which nothing can
    trigger while it can't be targeted.
- Done (census re-denominated; crafting, dye-slot and accessory effects):
  - `coverage_census` runs again, on the Essence dataset: 1369 learnable
    and 4360 reachable skill ids. `only_the_recorded_gap_is_reachable_from_a_skill_tree`
    is back on as well. Two `TODO(salvation)` markers are gone.
  - What is left on learnable skills is recorded in
    `RECORDED_OUT_OF_SCOPE`: `OpSweeper` (42, as before),
    `TriggerSkillByCombatPower` (11 skills, waits on Combat Power),
    `ElixirUsageLimit` (45471, the E9 stat points) and `MagicLampExpRate`
    (45408, the E11 magic lamp).
  - `CraftRate`/`CraftingCritical` (Master of Creation 53002, Critical
    Creation 53001) are stats now. The crafter's `CRAFT_RATE` adds to the
    success roll, a `CRAFTING_CRITICAL` roll gives a single equipable
    twice, and the three recipe windows report both (capped at 100).
  - `NewHennaSlot` (Expanded Potential of Dyes 45269) is
    `HENNA_SLOTS_AVAILABLE` over a base of 4, read by the empty-slot count,
    `HennaInfo`, `NewHennaList` and the draw. Java's slot array holds
    four, so a fifth slot it allows throws; here that draw is refused.
  - `HairAccessorySet` (Head Accessory Display 17192) flips
    `HAIR_ACCESSORY_ENABLED`, broadcasts and says which way it went.
    `UserInfo` and `ExCharInfo` read the variable instead of writing 1.
  - `AddTeleportBookmarkSlot` parses empty: its one carrier (45473) is a
    passive, and Java never runs a passive's instant effects.
- Done (ammunition and pistols):
  - Essence's ammunition is never equipped. A ranged shot finds a stack in
    the bag whose `getCrystalTypePlus()` matches the weapon's: arrows for a
    bow, bolts for a crossbow, an elemental orb for pistols. Every shot names
    that stack in an `InventoryUpdate`. `Inventory::equip_ammunition` is
    gone; `EnterWorld` takes a quiver an older save left in the left hand
    off again.
  - `isRanged()` takes in `PISTOLS`, so pistols get the ranged weapon mod,
    the bow shield bonus and the rest. A pistol shot needs its orb (or
    "You cannot attack, because you don't have an Elemental Orb", 13393),
    costs MP and arms the reload, but spends nothing and shows no gauge.
  - `CheapShot` (Silent Mind 946, the weapon blessings) is the `CHEAPSHOT`
    flag, read over buffs and started passives: a ranged shot costs no MP.
  - Ammunition skills (`AmmunitionSkillList`, `add/removeAmmunitionSkills`)
    are not modelled: no arrow, bolt or orb on this dist carries an item
    skill, so the list is empty. `BowCrossRodListener`'s left-hand clear on
    a bow's unequip has nothing to clear once ammunition is never worn.
- Done (replaced skills in the skill trees and the acquire packets):
  - The tree reads a swapped-out skill through its replacement, as Java's
    `getKnownSkill(getReplacementSkill(id))` does. `getAvailableSkills`
    offers the next level by the replacement's level, and unlearns the
    replaced originals' `removeSkill`s. `getAvailableAutoGetSkills` does
    the same when rewarding skills. A removed skill is looked up through
    `getOriginalSkill`.
  - `AcquireSkillList` writes the replacement's id, and its "new" byte
    checks the replacement. `SkillList` writes `getOriginalSkill` of each
    book id.
  - `RequestAcquireSkill` learns the original's tree entry under the
    replacement id. It refuses a skill `SkillData` does not hold (Java's
    null-skill check).
  - `RequestAcquireSkillInfo` now answers the CLASS type with
    `ExAcquireSkillInfo` (0xFE:0xFF): the original's entry, written under
    the replacement id, with the known skills the learn removes. The
    required items are flattened, as they are in `AcquireSkillList`.
- Done (`SkillCaster` drift, Salvation → Essence):
  - Reuse: under `TIME_DISTORTION` every cast waits 30 s longer, even a
    skill with no reuse, and Skill Mastery cannot shorten it.
    `MagicSkillUse` now carries the computed reuse.
  - Cast time: `(hitTime − cancelTime) / timeFactor`; Salvation took the
    cancel off the scaled time.
  - A `GROUND` + `FAN_PB` cast broadcasts `ExMagicSkillUseGround`
    (0xFE:0x2AA) 100 ms after it starts. A `GROUND` fan (`FAN`/`FAN_PB`)
    forgets its aimed spot as it lands.
  - `callSkill`: with `DisableRaidBossHealFromPlayers` or
    `DisableRaidBossBuffFromPlayers`, a player's heal or buff passes over
    raid bosses, and a cast left with no target ends. With
    `FlagPlayerOnRaidAttack`/`FlagPlayerOnChampionAttack`, an offensive skill
    or an auto-attack on a raid or a champion flags the player outright. A
    summon's owner is flagged by its skills only with
    `FlagPlayerOnSummonPetRaidChampionAttack`. All five keys default off.
    Hitting your own summon flags nothing.
  - Hate: `getHateRatio` scales hit hate and skill-see hate by the
    `SetHateGroup`/`Occupation`/`Race` parameters. Parity note: Java throws
    on 23 templates whose value is no enum constant or number
    (`attacker_group`, `race_dark_elf`, `elven_wizard`, …). 6 of them are
    spawned (20006, 20009, 20011, 20017, 20093, 20836). Ported as written,
    at the user's call: a player's hit on one wakes it with 1 hate but
    records no damage, no hit hate and no `OnAttackableAttack`. A
    skill-see that reaches one stops the scan there.
  - The cast-time raid-curse scan skips static skills and only a raid
    itself curses there, not its minions.
  - `triggerCast`: a triggered skill that is negative or deals damage
    flags its player against every playable it reaches, even at
    `effectPoint` 0.
  - Rush: `BlockRush` (Burning Cold 87079, Shillien's Curse 88032) is the
    `BLOCK_RUSH` flag, and a fly-type skill under it moves nobody. `DA1`/`DA2`
    onto a target stops both collision radii and 10 short of it.
  - No-ops: the renamed system messages keep their ids; the 3-argument
    `checkCondition(…, true)` is Salvation's 2-argument form.
  - Left:
    - `DA6`: no skill on this dist uses it.
    - The Einhasad Overseeing teleport delay (+2–6 s at levels 6–10): the
      reputation-driven Einhasad Overseeing system is not ported.
    - The Olympiad countdown gate: matches are not ported.
    - Clan-reputation and fame skill costs: not ported here, and not drift.
    - The raid curse: Java now curses in `callSkill` (per target, and in
      the 1000-range skill-see scan); the port still scans at cast start.
- Done (replaced skills: the carry-over):
  - `add/removeReplacedSkill`: when the outgoing skill is continuous and
    its buff lasts over 2000 s (a 1200 s buff doubled by Skill Mastery),
    the incoming skill is self-applied and restarts at that full duration.
  - Not ported, as nothing on this dist reaches them: `applyEffects`'
    buff-id swap (casts are redirected first, and no trigger, item or
    other path applies one of the 235 originals), and pets and servitors
    (no summon template holds an original).
- Done (Combat Power):
  - `CombatPowerHolder` is the player's `CombatPower` component. Each worn
    item adds `gearScore + (int) 1.2^enchant`, using `MathUtil.pow`'s
    squaring. No dist item sets `gearScore`, so a +0 piece is worth 1. The
    counter is ensoul for an item with any soul crystal option, item
    otherwise.
  - Java moves the counters on each equip, unequip and worn enchant change.
    The port compares against a ledger of worn items on every delayed stat
    pump, just before the stat triggers run. It keeps Java's drift: an
    item ensouled while worn came into the item counter and leaves from the
    ensoul one.
  - The skill counter sums the `CombatPower` effects (`mode="DIFF"`) over
    buffs and started passives: the weapon blessing passives 50392–50405
    and 50497. The A1 test skills 62129–62137 do nothing, as in Java.
  - `ExItemScore` (0xFE:0x390) goes out one second after the first change,
    like `sendCombatPower`'s task.
  - `TriggerSkillByCombatPower` (11 carriers) is `TriggerSkillByStat` over
    the total, for players. They are off `RECORDED_OUT_OF_SCOPE`, and the
    effect census is at 61 names, 2 learnable and 267 reachable.
  - Admin `//set<slot>` requests the delayed pump, since Java re-equips
    around the change.
  - Left: relic and Aden Lab counters (E10), and
    `mode="PER"` (no dist carrier; it builds to nothing).

### E8 — Restorations (1 week)
- ~~The Interlude `RecipeList`/`RecipeManager` crafting model~~: done in E1,
  because `Recipes.xml` would not load otherwise.
- Race village masters (6 subclasses): they spawn and route like
  `VillageMaster` since E1. Their race and teach-type overrides only matter
  to subclassing, which stays config-dead.
- Clan reward and hunting points (`ClanReward.xml`), and the
  `LevelUp*ReputationScore` keys.
- ~~The clan level 6–10 config keys~~: Essence Java parses them and nothing
  reads them ([config-keys.md](essence/config-keys.md)).
- Pledge V2 → V3 (Salvation never had V2): the V3 window and the
  donations.

Port from Essence Java; the `interlude` branch is only a hint.

- Done (clan bonus and hunting points):
  - `ClanReward.xml` loads into `ClanRewardData`: four members-online
    levels (7–28 members) and four hunting levels (3 267 000–13 068 000
    points), each a skill.
  - Clans keep their `clan_variables` (`Clan.vars`), loaded with the clan.
    Changed clans are stored every `ClanVariablesStoreInterval`, at the
    daily reset and at shutdown, as Java's `storeMe`/`saveNow` do. The table
    is off the persistence census's unused list.
  - Each online member's roster entry gains a minute a minute (Java's
    per-player task from login, in memory only). At exactly 30 minutes (Java's
    own constant) the clan gets the member's `PledgeShowMemberListUpdate`
    again. Members past `AltClanMembersTimeForBonus` count toward
    `MAX_ONLINE_MEMBERS`, which only ever grows. `getOnlineStatus` (2 for a
    member past that time) now feeds the roster and the update packet.
  - A kill's exp, through the vitality bonus multiplier when the kill uses
    it, adds `(int) exp / 2960` `HUNTING_POINTS`, solo and in a party.
  - The daily reset copies both counts into `PREVIOUS_*`, drops
    `HUNTING_POINTS`, zeroes the online minutes and every member's
    `CLAIMED_CLAN_REWARDS` (an offline member's row directly), and sends
    `ExPledgeBonusMarkReset` (0xFE:0x1B3).
  - The level a clan may claim reads the `PREVIOUS_*` values. A rise past
    the last announced level is broadcast (SM 6826/6827, with a new
    `SmParam::Byte`); a restored clan starts with its level announced.
  - `RequestPledgeBonusOpen` (0xD0:0x124) answers `ExPledgeBonusOpen`
    (0xFE:0x1B1) and `ExPledgeDonationInfo` (0xFE:0x2B1).
    `RequestPledgeBonusRewardList` (0x125) answers `ExPledgeBonusList`
    (0xFE:0x1B2). `RequestPledgeBonusReward` (0x126) activates the level's
    skill on the member and marks the type claimed.
  - Java quirks kept: an unset claim mask reads as all claimed, so a new
    member claims nothing until the first reset; the open window shows the
    top level's skill id for any reached level; type 2 passes the range
    check and then throws, so it does nothing.
  - Noticed, not changed: Essence's `Party.distributeXpAndSp` charges
    vitality without the `useVitalityRate` gate the port keeps from
    Salvation. To check with the kill-hook work (E9).
- Done (level-up reputation and the clan-war kill log):
  - `LevelUp*ReputationScore` (14 bands) and
    `LevelObtainedReputationScoreMultiplier` are parsed. An exp gain that
    raises a member's level pays their clan (from clan level 3) each band
    value for the levels above `LAST_PLEDGE_REPUTATION_LEVEL`, scaled and
    rounded up, with "Clan reputation points +$s1" (1781) to the members.
    The mark moves to the new level even when nothing is paid (no clan, or
    one below level 3), so those levels never pay later. Set-level paths
    (`//set_level`, subclass swaps) pay nothing, as in Java.
  - Essence's `ClanWar.onKill` drift: a mutual-war kill's two messages
    (3811/3812, renamed to their Essence names) now reach every online
    member, the killer and the victim included. With `ClanWarKillMessage`
    (dist False) both clans get `ExEnemyKillLog` (0xFE:0x373) instead, and
    the `PVP_STREAK` variable counts the killer's streak and clears the
    victim's.
- Checked (race village masters): `checkVillageMasterRace` and `TeachType`
  are read only by `VillageMaster`'s `Subclass` verb. With `MaxSubclass = 0`
  and 30109.htm's button commented out, that verb is dead, and the port has
  no `Subclass` verb. Nothing to port.
- Done (Pledge V3: clan exp, rank, announcement, enemy list):
  - `ClanLevelData.xml` loads (levels 0–11, up to 20 000 000 exp). Clans
    carry `clan_data.exp` and a rank. Every change to the exp is stored at
    once; Java waits for its next `updateClanInDB`.
  - `Clan.addExp` grows the exp while it stays within the top level's,
    takes one level once the next level's exp is reached, and credits the
    member's `CONTRIBUTION_<id>` clan variable. `CONTRIBUTION_WEEKLY_<id>` is
    written from the all-time total, as Java writes it. Sources: a player's
    kill of an attackable (2 in 100, 1 exp), and the clan exp item 94481,
    whose whole stack becomes exp and is destroyed 100 ms later. Java skips
    the item's `InventoryUpdate`; here the caller's still goes out.
    `//pledge setlevel` takes `0..=maxLevel` and sets the level's exp
    (`setExp`), credited to the GM.
  - `changeLevel` sets the rank and sends `ExPledgeLevelUp` (0xFE:0x1E1)
    before the level SM and `PledgeShowInfoUpdate`. `updateClanRanks` runs a
    second after boot and every 20 minutes. `PledgeShowInfoUpdate`,
    `PledgeShowMemberListAll` and `GMViewPledgeInfo` now write the rank
    (Salvation's port wrote 0).
  - `RequestExPledgeV3Info` (0xD0:0x1CA) answers `ExPledgeV3Info`
    (0xFE:0x27B), the war list page and `ExPledgeClassicRaidInfo`
    (0xFE:0x1D9, the `MA_C<clanId>` stage). `RequestExPledgeV3SetAnnounce`
    (0x1CF) lets any member store the clan notice and its show-at-login
    flag, and the window goes to the clan. `getNotice`'s bypass check and
    tag strip apply to the window and to the login notice.
  - `RequestExPledgeEnemyInfoList` (0x1CB), `…EnemyRegister` (0x1CC) and
    `…EnemyDelete` (0x1CD), with `ExPledgeEnemyInfoList` (0xFE:0x27C): the
    mutual wars and the ones the clan declared. Register asks no level or
    member count and does not store an answered declaration. Delete costs
    500 reputation with no reputation check.
  - `mutualClanWarAccepted`'s two "declared" flags are now ported, for both
    `RequestStartPledgeWar` and the enemy register. A war goes MUTUAL once
    both flags are set. Java hands the clan declared on as `attacker`, so the
    answer marks the declarer, and the declarer must declare again. The
    flags are not stored, as in Java. `RequestStartPledgeWar` now matches
    Java's branches: WIN by `getClanWarState`, then the raw state. A
    DECLARATION war (only a stored row can hold one) is replaced by a fresh
    declaration, as Java's `addWar` replaces it.
  - Essence's `AllyCreate` (0xD0:0x2D7, the alliance window) refuses with
    `ExAllianceCreateResult(0)` (0xFE:0x3C6). `createAlly` answers 1, also
    for the village master's bypass.
  - New `PacketReader::read_sized_string`.
- Done (clan donations):
  - `RequestExPledgeDonationInfo` (0xD0:0x1F5) answers
    `ExPledgeDonationInfo` with the points left (`CLAN_DONATION_POINTS`, 3
    when unset) and whether a day has passed since `CLAN_JOIN_TIME`. The
    recruitment board's two join paths stamp that time. Accepting an
    applicant stamps the accepting player, as Java does.
  - `RequestExPledgeDonationRequest` (0x1F6): 100 000 adena for 50 clan exp,
    or 100/500 L-Coins for as much exp and as many honor coins
    (`setHonorCoins` sends `ExPledgeCoinInfo`). A failed payment answers
    `ExPledgeDonationRequest` (0xFE:0x2B2) with failure, and then Java's tail
    still runs: a point spent, the critical roll, the item list, success
    and the info. Nothing checks that a point is left.
  - The critical roll (5 in 100, L-Coin donations): 200/1000 more honor
    coins, and every member, offline ones too, gets a
    `PLEDGE_DONATION_CRITICAL_SUCCESS` mail with 1/5 Honor Coin Pouches
    (95672). `MailType` now lists Essence's types through that one. The
    birthday gift and this mail share `mail::send_system_mail_with_item`.
  - `RequestExPledgeContributionList` (0x1F7) answers
    `ExPledgeContributionList` (0xFE:0x2B3) with the members who have
    contributed, weekly then all-time. Login sends it with every member, as
    `EnterWorld.notifyClanMembers` does.
  - The daily reset, after the clan bonus, drops every clan's
    `CONTRIBUTION_WEEKLY_*` (daily, despite the name) and everyone's
    `CLAN_DONATION_POINTS`. Java's DELETE skips online characters through
    `characters.online`, which the port does not keep. The port deletes
    every row, which is safe because online variables live in memory.

### E9 — Core Essence systems (10–12 weeks)
These are the systems EnterWorld or the client UI assume, in order:
1. Auto-play / auto-use: native packets on top of the existing loops.
   - Done (auto play):
     - The `.play`/`.playskills`/`.playitems`/`.playpotion` voiced commands
       and their HTML panels are gone. Essence has neither; the client's
       auto-play window and the auto-use shortcuts are the front end.
       `.apon`/`.apoff` (`AutoPotions.ini`) stay.
     - `ExAutoPlaySetting` (0xD0:0x179) is echoed with
       `ExAutoPlaySettingSend` (0xFE:0x222). With `EnableAutoPlay` it is
       stored in `AUTO_USE_SETTINGS`, and its switch starts or stops auto
       play. `restoreAutoSettings` at enter world sends the stored window and
       marks the client's first (disabled) setting to be ignored. The loop
       restarts only under `ResumeAutoPlay`.
     - `ExRequestActivateAutoShortcut` (0xD0:0x173) flags every slot holding
       the same thing (`ExActivateAutoShortcut`, 0xFE:0x21B) and remembers
       the positions in `AUTO_USE_SHORTCUTS`. The sorting:
       - a non-potion item → the supply items;
       - a potion on page 23 → slot 1 is the potion, slot 2 the pet potion;
       - a skill → the attack skills if it has a negative effect, the buffs
         otherwise;
       - anything else → an action.
       Position -1 is the supply pages' switch for every item on 22 and 24.
     - `ShortcutInit`/`ShortcutRegister` carry the auto-use byte.
       `restoreAutoShortcutVisual` reflags the slots at login, after a
       shortcut change, after learning a skill, and after a teleport.
       `restoreAutoShortcuts` switches the contents back on at login.
     - `RequestShortcutReg` echoes `ExActivateAutoShortcut` too. Replacing or
       deleting a switched-on slot hands its auto use to the other slots
       holding the same thing; with none left, it takes the thing off auto
       use. Java passes an item's object id to `removeAutoSupplyItem`, so an
       item stays on.
     - Essence's `deleteShortcut` sends nothing, so deletion, the macro
       cascade and `removeSkill` no longer send `ShortcutInit`.
     - The AutoPlay loop now runs every 700 ms, as in Essence:
       - pet and servitor attacks on actions 16 and 22;
       - a caster (no Auto Attack action 2 under `AutoPlayAttackAction`)
         walks to a target more than 900 away;
       - the attack is re-submitted, and the idle nudge reproduces Java's
         heading-as-degrees point;
       - the Spoil/Sweeper corpse branch;
       - pickup takes the first eligible item;
       - the target is the nearest creature (players too) within 600 or
         1400, with `|dz| < 800` and a reachable path;
       - mode 4 (counterattack) takes any monster. Its player half needs the
         Einhasad overseeing level, which no ported effect sets.
       - A new target gets `ExAutoPlayDoMacro` (0xFE:0x223), and the client
         attacks with its macro.
       - `AssistLeader` follows by walking to the leader: the port has no
         player FOLLOW intention.
     - The AutoUse loop (300 ms) runs a pool fed by the add/remove calls:
       - The supply items check the olympiad ban, the item's conditions, and
         that the pet is not under the skill either.
       - The pet potion is new.
       - Buffs stop in a peace zone, while casting or attacking, and
         mid-teleport. `canCastBuff`'s abnormal comparison and cast range
         are ported, and the cast goes on a friendly playable target or on
         the caster.
       - Attack skills fire only during auto play, one per pass, in turn
         (`_skillIndex`). A guard is skipped outside modes 0 and 3.
       - Actions run through the action-bar dispatch, behind the bot-report
         penalty and the transform list. A summon skill action needs
         `canSummonCastSkill`.
       - A revalidation outside a peace zone puts a non-empty auto use back
         in the pool. A teleport stops both loops and sends the window
         switched off.
     - Not ported: the queued-skill clear, the attach skills, the `ClassChange`
       effect's and `//editchar`'s auto-use removals, and the
       `sendSkillList` hook of `restoreAutoShortcutVisual`.
2. Teleport list / shared teleport.
   - Done (teleport list):
     - `TeleportListData.xml` (209 places; one is commented out) and
       `RaidTeleportListData.xml` are loaded. A place with `<location>`
       children picks one of them at random.
     - `ExRequestTeleport` (0xD0:0x169) runs Java's checks in order:
       - dead;
       - movie, fishing, instance, event, olympiad match, observer, timed
         hunting zone (`LAST_HUNTING_ZONE_ID`), store mode;
       - combat or casting under `TeleportWhilePlayerInCombat` (new config,
         true on this dist);
       - negative reputation under the karma configs, `cannotEscape`;
       - a running siege over the destination under
         `TeleportWhileSiegeInProgress`.
       Past `MaxFreeTeleportLevel` a special place costs L-Coins, and any
       other costs its price × 0.99 in adena (Java's "tempfix").
     - `ExTeleportToRaidPosition` (0xD0:0x19B) needs the boss up: a grand
       boss at status 0, or a live raid boss on a `dbSave` spawn. The day's
       first trip is free and stamps `LastFreeRaidTeleportTime` before the
       L-Coin check; the rest cost L-Coins. `RequestRaidTeleportInfo`
       (0xD0:0x19A) and the trip answer `ExRaidTeleportInfo` (0xFE:0x246).
     - Both end in `castTeleportSkill`: auto play and auto use stop and the
       window goes out switched off, then Teleport (60018) is cast, or
       Glorious Teleport (60020) under Glorious Quick Escape (45429). The
       new `TeleportToTeleportLocation` effect lands the **effector** on the
       stored location and clears it. `TeleportState` keeps the location and
       the `isCastingTeleportSkill` deadline (hit time + 1 s, where Java
       sleeps the packet thread); the quest packets in item 3 read it.
     - The favorites (0xD0:0x1B5/0x1B6/0x1B7) keep `FAVORITE_TELEPORTS` and
       answer `ExTeleportFavoritesList` (0xFE:0x268). As in Java, the add/del
       sweep re-checks the requested id rather than each stored one.
     - `ExShowTeleportUi` (0xFE:0x21A) opens the window. It is sent from the
       `Teleporter` bypass `showTeleportList` and from the new
       `TownGatekeepers` script, which takes over the first talk of the 18
       town gatekeepers.
     - Not ported: `isPrisoner` (the prison is E10), the training camp
       (E11.6 adds it), and `isImmobilized`, which nothing sets on a player.
   - Done (shared teleport):
     - `Say2`'s share flag reaches the channels.
       - General, shout, trade, party, clan, alliance and world check the
         `ShareLocationLcoinCost` L-Coins (50) and the place, then charge
         the fee. The place rules out a movie, fishing, the special places
         and a siege zone. World chat checks before its reuse window and
         charges after it.
       - Hero voice and the three party-room channels share for free, as
         Java passes the flag on unchecked.
     - `CreatureSay` writes `c 1, h id` for a shared line. Java takes a new
       `SharedTeleportManager.nextId` in `writeImpl`, so each listener gets
       a location of their own (five trips each, at the speaker's spot). The
       port stamps the id per recipient; the clan, party, alliance and
       command-channel deliveries now go member by member.
     - `ExRequestSharingLocationUi` (0xD0:0x1A4) answers
       `ExShowSharingLocationUi` (0xFE:0x255) with the fee, and
       `ExRequestSharedLocationTeleportUi` (0xD0:0x1A5) answers
       `ExShowSharedLocationTeleportUi` (0xFE:0x256). Both packets carry
       `id * 256 + 1`.
     - `ExRequestSharedLocationTeleport` (0xD0:0x1A6) refuses:
       - a spent or unknown location;
       - the sharer themselves (by name);
       - fewer than `TeleportShareLocationLcoinCost` L-Coins (400);
       - the share place list.
       Otherwise it charges, takes a trip, and teleports straight there,
       with no skill.
     - Alliance chat was a stub that always refused. `ChatAlliance` is now
       ported: every online member of the alliance's clans hears it, and its
       jail gate has a GM escape. `YOU_ARE_NOT_IN_AN_ALLIANCE` was 4203
       (Java's `_2`); every Java call site sends 465.
     - Not ported: `ChatUniversal` (type 29, the premium channel); the
       client's type 29 is still dropped as unknown.
3. The `NewQuestData` engine and the race lines Q10001–Q10164 (D8).
   - Done (engine):
     - `NewQuestData.xml` is loaded in file order (383 quests): locations,
       conditions, goal and rewards, with `maxLevel` defaulting to the
       experience table's maximum.
     - `canStartQuest` follows `addNewQuestConditions`:
       - the class list;
       - each registered pre-quest completed, or any of them with
         `oneOfPreQuests`;
       - the level range, only when the quest has pre-quests (Java's
         placement).
       Java checks registration while the quest itself is constructed, so a
       pre-quest loaded later is skipped. The port checks the whole registry.
       That changes five E12 quests whose pre-quest list names a higher id
       (10304, 10321, 10340, 10411 and 10426).
     - As the `Quest` constructor does, a registered quest's type 1 entry
       gives it first talk on its start NPC and a different end NPC (added
       to the registry at boot), and its goal item is taken at exit unless
       the script names its own quest items. No quest on this dist is type
       4 (item talk).
     - `QuestState` sends the Essence packets:
       - a cond change sends `ExQuestUI` + `ExQuestNotification` instead of
         `QuestList` + `ExShowQuestMark`;
       - `setState` sends nothing;
       - `startQuest` also sets count 0 and sends `ExQuestAcceptableList`;
       - an exit sends the notification (a forgotten quest still reads
         STARTED with its count) and `ExQuestUI`.
       New on the ctx: `set_cond_step` (`setCond(int)`, the middle sound at
       DONE), `count`, `set_count`, `quest_data`, `can_start_quest`,
       `reward_player`, `teleport_to_quest_location`, `send_accept_dialog`
       and `send_end_dialog` (2 s later, as a scheduled task).
     - `rewardPlayer`:
       - the reward items;
       - below `rewardLevel`: the exp up to it, a full heal and CP;
       - `rewardExp` and `rewardSp` through the raw stat adds, with no
         acquisition message and no pet share (`death::add_exp` /
         `add_sp`).
     - `teleportToQuestLocation` reuses the teleport window's checks without
       the store, siege and fee parts, then casts Teleport.
     - Server packets: `ExQuestDialog` (0xFE:0x339), `ExQuestNotification`
       (0x33A), `ExQuestNotificationAll` (0x33B), `ExQuestUI` (0x33C),
       `ExQuestAcceptableList` (0x33E) and `ExTeleportUI` (0x31F).
     - Client packets:
       - `RequestExTeleportUI` (0xD0:0x259);
       - `RequestExQuestTeleport` (0x26C) and `RequestExQuestComplete`
         (0x26F), both ignored while teleporting or casting Teleport;
       - `RequestExQuestAccept` (0x26D), which drops a declined dialog;
       - `RequestExQuestCancel` (0x26E): an unfinished quest is forgotten,
         then `ExQuestUI` + `ExQuestNotificationAll` and the new
         `on_quest_aborted` hook;
       - the three list requests (0x270–0x272).
     - `sendQuestList` (`ExQuestNotificationAll`, then the accept dialog for
       the first startable quest) runs at enter world and on each level
       gained, unless `DisableTutorial` is set.
     - `RequestQuestAbort` now sends `QuestList` for any existing state, as
       Java does, and runs `onQuestAborted`.
     - The Salvation `Q00255_Tutorial` script is removed: Essence has none.
       NewbieGuide's shot reward still looks for its state, as in Java, and
       never finds it.
     - Not ported: the `isPrisoner` refusal on the teleport button (the
       prison is E10), and the `ON_PLAYER_QUEST_ABORT` / `COMPLETE` events
       (no listeners).
   - Done (race lines):
     - Q10001–Q10164 are registered. The 164 Java scripts are copies of a few
       shapes, so they are one `RaceQuest` type (`scripts/race_quests`) and a
       table with one entry per script. The table was extracted from the Java
       sources, and every group of identical sources gets identical settings.
     - The settings, each copying a Java variation:
       - `ACCEPT`: plain, teleporting straight away, paying the reward
         (Q10139), or giving shots (Q10128, Q10129, Q10159).
       - `TELEPORT`: the standard three trips; without the arrival DONE
         (Q10148, Q10149); or starting the quest with no check and only
         teleporting (Q10115).
       - `COMPLETE`: exit, then the reward. Then the class change alarm for
         a first-class-group class (with a voice in Q10162). Then the next
         quest's dialog: inside the DONE branch; on every `COMPLETE` with a
         state; the first startable of two (Q10023, Q10036, Q10037,
         Q10038); or by sex (Q10127). Q10130 offers its next quest with the
         START dialog.
       - First talk: the talk goal (the opening quests), the START/END
         dialogs (with or without the count 0 test), or Q10164's offer or
         finish.
       - Kill: the goal at once (Q10148/Q10149 also from ACT), one toward
         it, or Q10048's collect without the shortfall test. Q10162 adds
         the item-get sound.
       - Login: the opening quests' voice (by class for Q10023, Q10036,
         Q10049) or START dialog, gated on the tutorial.
       - The 15 class transfer quests: any quest accepted finishes a started
         one (Java's listener ignores which quest); a level change offers it;
         at login (`SECOND_CLASS_GROUP`) and on a profession change (each
         script's own class test, including the `(... && classId > fighter)
         || classId > mage` precedence of Q10034, Q10047, Q10058) the goal
         fills.
       - Q10162 starts itself when its item 105436 arrives.
     - New engine hooks: `on_quest_accept` (`ON_PLAYER_QUEST_ACCEPT`, fired
       by `start_quest` after its packets), `on_profession_change` (from
       `set_class_id`; Java also fires it as a character loads, before any
       listener could see a quest state change), and `item_add_ids` /
       `on_item_add` (`ON_PLAYER_ITEM_ADD`, from the inventory add choke
       point).
     - Next-quest dialogs name quests outside the range (Q10301, Q10510) as
       Java does; those land in E12.
     - Not ported: Q10164's Cognition cast, which only runs when its quest
       and end locations match, and they never do.
4. Essence pets: acquire, evolve, extract, types.
   - Done (E9.4a, 2026-11-03): types, skills and evolve.
     - Data: `PetTypes.xml` (`PetTypeData`) and `PetAcquireList.xml`
       (`PetAcquireList`); the pet files' `index` and `evolveLevel`.
       `PetDataTable`'s "first match" lookups walk Java's `HashMap` order,
       bucket by bucket, so `getPetDataByItemId(103576)` is 16128, not
       16125.
     - Evolve state: `pet_evolves` and `pet_skills` load and store with the
       character's `pets` rows (`PetRow.evolve`, `PetRow.skills`). Java
       writes both at once; here they go out with the next character save,
       and a summoned pet's skills are written back on every save, not only
       at unsummon. `Pet.restoreSkills` deletes the rows after reading them,
       and the row's list is cleared the same way.
     - `SummonPet` picks the species by the evolve row: the collar's first
       `None` species, else the stored index at the stored level.
       `PetSummonInfo` sends the species' evolve level and npc id.
     - `ExPetSkillList` at summon (`Summon.onSpawn`) and after a skill is
       learned. A learned passive pumps the pet's stats like a shared
       passive. `PetSkillUse` still casts only `PetData`'s level-gated
       skills, as in Java.
     - `RequestExAcquirePetSkill`, as written: no pet level or evolve check,
       and the first listed item it can destroy pays.
     - `ExEvolvePet`: the ten gates, then stage one (level 40, 94096 or
       103391) or stage two (level 76, 94117 or 103392). Stage one draws a
       `First` species of the collar and adds a random `PetTypes` stat
       skill. Stage two takes the old npc id + 2. The generated name only
       sets the collar's `customType2`, because `Npc.getName()` stays the
       template's.
     - Java quirk kept: `ItemInfo` reads its owner through
       `item.asPlayer()`, which is always null, so the item packets never
       carry the `PET_EVOLVE` block.
   - Done (E9.4b, 2026-11-03): pet equipment and extraction.
     - `ExPetEquipItem` / `ExPetUnequipItem` move an item between the
       owner's bag and the shared pet bag, keeping the instance. Equip
       refuses (1518) a part above `hairall`, an enchanted weapon, a shield
       or sigil, a timed or shadow item, and an `additionalName` with
       "event" (the new `ItemTemplate.additional_name`). Unequip reads the
       owner's talisman, brooch, agathion and artifact slots, as Java does,
       and refuses hand gear while the owner holds the orc fortress flag.
     - Not ported: the mid-cast and mid-attack equip deferral (the move is
       immediate); `canManipulateWithItemId` has no inventory-block
       counterpart; `isItemSlotBlocked` is never set for pets.
     - `PetExtractData.xml` (`PetExtractData`) and `ExTryPetExtractSystem`
       → `ResultPetExtractSystem`. Level and exp follow `Pet.restore` (a
       saved row's raw level, exp raised to its floor; no row: level 1, the
       Sin Eater at its owner's, no exp). `exp / extractExp` extract items,
       `extractCost` per item and `defaultCost` once, then the collar is
       destroyed.
     - Java quirks kept: the pet bag moves to the owner before the row and
       the fees are checked, so a refused extraction still empties it; a
       count of 0 makes the non-adena destroy fail with no result packet.
     - `ShowPetExtractSystem` has no sender in Java and none here.
5. Daily missions and mission level.
   - Done (E9.5a, 2026-11-03): daily missions, and the mission level's
     season data and points.
     - Data: `DailyMission.xml` (`DailyMissionData`; 76 live rows, the rest
       sit in a comment) and `MissionLevel.xml` (`MissionLevelData`). With
       no current season the mission point rewards are dropped at load.
     - Entries: `character_daily_rewards` loads and saves with the
       character (`DailyMissions`), not on every change. Java's
       `recentlyCompleted` lives in its handler cache, which outlives a
       logout and is cleared only by the mission's reset; it is
       `World::daily_mission_recent` here.
     - Handlers the dist uses: `monster` (the killer's own kill of a
       `Monster`-subtree NPC; party or channel members in `AltPartyRange`
       and at most five levels under it), `level`, `loginweekend`,
       `olympiad` (wins, and losses too since no row sets `winOnly`),
       `joinclan` (clan join and clan create), `spirit` (no row sets
       `kind`, so Java registers no listener: never progresses) and
       `enchanthenna` (its event waits on E9.11's henna potential).
       `quest`, `siege`, `boss`, `fishing`, `purge`, `useitem` and
       `loginmonth`'s rows do not exist; `loginmonth` is ported anyway, the
       rest are not. `startHour` / `endHour` are not ported (no row).
     - Packets: `RequestTodoList` (tab 9) and `RequestOneDayRewardReceive`
       (the `PlayerAction` flood gate and the 300 ms `RewardRequest` lock,
       which `hasRequests` now sees) → `ExOneDayReceiveRewardList` and
       `ExConnectedTimeAndGettableReward`; both also at `EnterWorld` and
       after a level change. Rewards: items, clan exp, mission points.
     - Mission level: `MISSION_LEVEL_PROGRESS_<season>` parsed once at
       `EnterWorld` into `MissionLevelProgress`, created when absent;
       `calculateEXP` and `storeInfoInVariable`.
     - Daily reset: each `dailyReset` mission but the level ones drops its
       completed entries (offline through the database) and its recent
       flags.
     - Java quirks kept: `duration` is read as a `MissionResetType` from a
       string and so is always `DAY`; weekly and monthly rows reset only by
       `dailyReset`. Unfinished progress survives the reset. `isAvailable`
       promotes a finished entry but answers `false`, so such an entry
       needs a second claim. A second clan join completes the clan mission
       unpaid. `loginweekend` opens Saturday to Monday before 06:00 in an
       hour's first 30 minutes. Clan exp is announced under the mission
       points' item name. The list's progress is 0 for an available row
       and the level for a level row.
     - Deviations: dates and weekdays are UTC, as elsewhere in the port.
       The olympiad hook fires on a win only; Java's both-disconnected tie
       also counts both as losers, which the port's draw does not tell
       apart. Java's level and login events are async; here the login
       handlers run on the loaded entries before the enter-world burst
       (Java raises the event before it sends the list), and the level
       handler before the count and list are sent.
   - Done (E9.5b, 2026-11-03): the mission level window.
     - `RequestMissionRewardList` → `ExMissionLevelRewardList`: the normal
       and key rows up to the level, in Java's `HashMap` key order (so the
       key rows run 16, 4, 20, 8, …), then the special/bonus row, the
       percent of the *current* level's row, the season's year and month
       and the claimable counts. Level 0 sends Java's single placeholder
       row.
     - `RequestMissionLevelReceiveReward`: normal, key, special and bonus
       rewards under the shared `RewardRequest` lock; a refused claim gets
       no answer and no lock. A season paying the bonus per level hands out
       the lowest open bonus level whatever level was asked; `BonusReward`
       is dropped when such a season's progress is read.
     - `RequestMissionLevelJumpLevel`: 1000 L-Coins, taken silently, set
       the level to Java's literal 30 and keep the exp; the answer is the
       daily mission list. Short: SM 6800 and `ActionFailed`.
6. Timed hunting zones.
   - Done (E9.6a, 2026-11-03): the zones without an instance.
     - `TimedHuntingZoneData.xml` (15 zones, in Java's `HashMap` order) and
       the 21 `TimedHuntingZone` areas of `timed_hunting.xml`.
     - The window: the list (0x181 → 0x22C), entry (0x182) and leave
       (0x183). The list hides the off-week swap zone, shows a lapsed,
       empty zone's fresh allowance, and keeps Frost Lord's Castle closed
       unless `AvailableFrostLord` is set (its script is not ported).
     - Entry keeps Java's guards and order. The adena fee needs strictly
       more adena than the fee. Re-entry from inside is allowed and pays
       again: Java's guard is commented out.
     - The zone area: walking in without time sends a non-GM to town;
       with time it starts the minute countdown. The countdown warns
       under five minutes and expels at zero. It keeps beating while the
       player is elsewhere, as Java's task does.
     - On arrival from a teleport, a player outside the area gets the exit
       packet, which also zeroes `LAST_HUNTING_ZONE_ID`.
     - Death inside:
       - `Die` carries only the restart-place mask, with the ten-minute
         clock.
       - The corpse goes to town when that clock runs out.
       - Restart type 25 goes to the exit, then the town; a type with no
         case of its own goes back to the entrance.
     - Login and logout:
       - Character select moves a character that logged out inside to the
         exit or the town, and clears the zone variable.
       - EnterWorld removes the zone variable at its end.
     - The daily reset clears the non-weekly zones' variables, and on
       Wednesday the weekly ones. The week swap flips `IS_EVEN_WEEK` and
       stamps the next Wednesday 06:25.
     - `AddHuntingTime` (the 31 time stones): charges the clock and the
       refill pool, or refunds the stone.
       - Java compares the pool (seconds) with the charge (milliseconds),
         so a pool over 3,600,000 refuses.
       - An untouched zone charges on top of its fresh allowance.
     - Summon Friend refuses a target in a zone, or a summoner in one.
     - Not ported:
       - `CanUseHuntingTimeIncreaseItem`: no skill uses it.
       - The PvP / no-PvP flags: no zone sets them.
       - `deleteMe`'s teleport to town: character select covers it.
       - The other zone gates, because their Rust features don't exist
         yet: Essence olympiad matchmaking, party inquiry, revenge, hunt
         pass, Balrog war, bookmarks and `TeleportToPlayer`.
     - Deviation: a player leaving an instance on expiry or decay is not
       taken out of it.
   - Done (E9.6b, 2026-11-03): instance re-entry penalties, and the
     Training Zone (108 → template 228) through the timed window.
     - The penalty store (`character_instance_time`):
       - Loaded at boot (future rows only).
       - Kept in `InstanceManager.reenter`.
       - Stored with insert-ignore, deleted when found expired.
     - `<reenter apply>` and its resets are parsed;
       `calculateReenterTime` runs in UTC on a Sunday-first week.
     - `InstanceNames.xml` is loaded.
     - `setReenterTime` stamps every allowed player and sends SM 2720. It
       names the instance as an `InstanceName` param, or as the template
       name when InstanceNames has no entry. It runs:
       - on `ON_ENTER` after the group enters;
       - in `finishInstance` on `ON_FINISH`;
       - in `destroy` when `empty > 0` and `ON_FINISH`.
     - `enterInstance` refuses a member still under penalty (SM 2100).
     - The `Reenter` and `NoParty` conditions are ported.
     - `/instancezone` (`ExInzoneWaiting`) and `//instancezone` list the
       live penalties in Java's map order. `//instancezone_clear` deletes
       one; its page gained Java's `<title>`.
     - The window's solo cooldown checks are in: Training Zone 228, and
       the shared Transcendent 208–213.
     - Wire fix: Essence writes the castle-name, sys-string and
       instance-name SM params as shorts. The port wrote ints.
     - Not ported: the `InstanceZoneInfo` action. This dist's ActionData
       has no row for it.
   - Done (E9.6c, 2026-11-03): the `TrainingZone` script (228).
     - Instance script hooks: `instance_template_ids` plus
       `on_instance_created` / `enter` / `leave` / `destroy`, dispatched on
       the template.
       - Created fires after the default spawns, naming the creator, so
         `create_from_template` now takes a `creator`.
       - Enter fires on joining and on the login restore.
       - Leave fires on `exit` only; Java fires none on logout.
       - Destroy fires first in `destroy`.
     - The script itself:
       - Toka's and Eri's buffs.
       - Grown's grounds: `choose_zone` despawns `Mobs_1`–`Mobs_20` and
         spawns the pick.
       - Grown's shout every 11 s from its first sighting.
       - Tind's pages and teleports.
       - `SPAWN_BOSS` 50 min after creation: the pick's raid, respawn
         stopped, announced to the instance.
       - Training Time (48489) and the `TIME_LEFT` timer on enter.
       - On leave, twice as Java registers it: the timer hidden, the buffs
         stripped (except stay-after-death and the five kept ids), and the
         zone window closed.
     - Java quirks kept:
       - The `Mobs_21` pick is never despawned.
       - `onInstanceDestroy`'s cancel matches no timer.
       - With no ground chosen, the farm teleport and the boss do nothing.
     - Instance spawn lines carry a `Spawn` identity. `stopRespawn` and
       `despawnGroup` switch a line off, including a dead NPC's pending
       respawn. Group names match case-insensitively, as
       `getGroupsByName` does.
     - Fixes found on the way:
       - `broadcast_from` now reaches the speaker's own instance; it was
         overworld-only, so instance NPCs' speech went nowhere.
       - An effectless continuous skill lands as a buff (Java adds its
         `BuffInfo`), as Training Time needs.
   - Done (E9.6d, 2026-11-03): the `TimedHunting` script. The window's
     instanced zones now enter through its `ENTER` event; the solo ones
     (Training Zone 228, Transcendent 229, Ironheart 1032) go in by
     `enterInstance`.
     - Transcendent (229):
       - A random manager (34120–34126) spawns on the first entry.
       - The first talk shortens the instance to 10 min and sends a random
         zone backdrop (`ExChangeClientEffectInfo`). It swaps the 63
         normal skills for their transcendent versions and starts the
         event.
       - Every talk casts the race or class buff: Kamael 45198; Warg
         52050, at level 2 under Ancient Power; otherwise 45197. The page
         names the class (`classList.xml`, new `ClassListData`) and the
         swapped skills.
       - The event: the `TIME_LEFT` timer, the class's skill banner, and
         waves by level band from 10 s, every 5 s, while only the manager
         stands. A wave is treasures, monsters, or a keeper.
       - The attackables are deleted 30 s before the end, and the instance
         finishes at the end.
       - A keeper wears its type's title (NpcInfo `TITLE_NPCSTRINGID`, new
         `Npc.title_string`) and pays its type once per instance.
       - `FINISH` stamps the daily re-entry and destroys the instance.
       - Leaving hides the timer, closes the zone window, strips the three
         buffs and restores the skills.
     - Java's thread-pool tasks are script timers keyed by instance and a
       per-`startEvent` sequence, so a re-entry's second set runs beside
       the first.
     - Java quirks kept:
       - Re-entering Ironheart runs `startEvent` with no duration, which
         finishes the instance at once. Its skills stay swapped, since
         the leave hook is 229's only.
       - Leaving clears `TimedHuntingTaskFinished`, so the waves restart
         on re-entry.
       - The window checks 229's cooldown against 208–213, so a repeat
         entry pays the fee before the `Reenter` condition refuses it.
   - Done (E9.6e, 2026-11-03): `KelbimFortressManager` and
     `PaganTempleManager`, with the shared timed zones 27 / 28.
     - New script hooks:
       - `on_load` runs every script once at boot, after the world's
         spawns.
       - `on_instance_status_change` fires on `Instance.setStatus` for the
         script's templates; `ctx.set_instance_status` now notifies it.
     - Each manager builds a permanent instance at load, numbered by its
       template (1020 / 1021); new instance ids skip a live one, as
       `getNewInstanceId` does.
     - The window's shared zones enter the template's live world, or a
       new one, at the zone's own entrance: no instance conditions, nothing
       allowed. `enter_at` is the entry at a given spot, and an enter hook
       that ejects now keeps the player out.
     - The weekly cycle:
       - Opens Monday 00:00 and closes Saturday 00:00.
       - Elite hours start Friday at 18:00. The boss's status comes at
         22:00, as do the Pagan Temple's second-hall elites.
       - Opening opens the entrance doors and spawns the halls.
       - Closing ejects everyone, shuts the doors, despawns the groups,
         clears the fight parameters and arms the reopening.
       - Andreas's status spawns his escort and, at random, the Bloody or
         the Normal Andreas, which does not respawn.
     - The managers' Java tasks live in instance parameters, so any script
       can stop them. Here they are script timers on no NPC and no player,
       and `stopTask` cancels them whichever script set them.
     - `spawnNpcsGroup` is `ctx.spawn_npcs_group`: a group with a living
       NPC is left alone.
     - Java quirks kept:
       - `onInstanceCreated` runs twice: from `onLoad` and from the
         created event.
       - Kelbim's entrance doors start shut: going `NORMAL` opens them,
         then creation closes all six.
       - Closing Kelbim respawns `hottime_mobs`.
       - Closing stops neither boss task; the next opening replaces it.
       - The Pagan Temple ejects anyone entering while closed, after the
         window has taken the fee.
   - Done (E9.6f, 2026-11-03): Kelbim's Fortress content.
     - `KelbimFortressNpcAction`:
       - Grocer Monin's page.
       - The courtyard device (18828): the fortress stops for 100k / 200k
         / 500k adena.
       - The roof device (18829), and 18828's roof options once Kelbim is
         in his second form. The fee is free at Teleport Overload 0, then
         2.5M plus 150k a level, and each trip adds an Overload level
         (48690).
     - The `KelbimRaid` scripts:
       - The first form (29206) spawns undying on `KELBIM_FIRST`.
       - Attacks and spell ends start the 2 s `KELBIM_CHECK_STATUS`
         think:
         - a guard group for each 5 % of HP lost, down to 50 %;
         - Reflection Armor kept up, otherwise Dancing Blade or Cloud of
           Dark;
         - below 40 %, a coin flip each beat to go to the roof
           (`KELBIM_SECOND`), and the undying flag dropped.
       - The second form (29205) spawns on `KELBIM_SECOND`. Killing either
         form ends on `KELBIM_DEAD`, which the manager answers by shutting
         every door.
       - The guards (18853–18859) cast the attack that matches the guard
         status when hit.
     - Shared tasks may carry an NPC (Kelbim's think holds Kelbim). They
       are cancelled on any NPC with no player.
     - NPC damage now honours `setUndying`: HP stops at 1, as
       `CreatureStatus.reduceHp` does. This also makes Queen Ant's larva
       truly unkillable.
     - Java quirks kept:
       - Nothing calls `setStatus(KELBIM_FIRST)`, because the manager
         changes status through its own handler only, so Kelbim never
         spawns on the schedule. The raid runs only when the status is set
         for real.
       - `PHASE_CHECK` is read, never set, so the under-40 % coin is flipped
         every beat, and the kill flips it too.
       - The second form's guards are the first form's groups, and they do
         not attack.
       - A bad teleport option, or a roof trip before the second form,
         ejects the player from the fortress.
       - Overload above 40 has no fee entry, so nothing happens.
   - Done (E9.6g, 2026-11-03): Pagan Temple content.
     - `PaganTempleEliNpc` (34379):
       - the temple stops for 0 / 500k adena, and from `ANDREAS_BOSS`
         Triol's altar for 1M / 1.5M;
       - an altar trip needs a Triol's Revelation (15993) standing, puts
         the player on the fight list (Eli's `-ex` page), and every tenth
         trip takes a Revelation away.
     - `PaganTempleJulNpc` (34382): his page.
     - `PaganTempleMonsterGuard`:
       - a Triol Priest or High Priest at 80 % HP calls three guards and
         two guard warriors once, each sent at a random player on its hate
         list; they go when the priest dies;
       - a Praetorian's death raises the first `TRIOLS_REVALATION_n` not
         standing, its script value set to n.
     - The `AndreasRaid` scripts:
       - attacks and spell ends on the Normal (29211) or Bloody (29212)
         start the 2 s `ANDREAS_BOSS_THINK_TASK`;
       - each beat spawns the five acolyte groups, sent at random players
         within 600 (the Normal at 80 / 60 / 40 / 20 %, the Bloody on every
         beat under 95 %), then rolls the form's skill rotation;
       - killing him is `ANDREAS_DEAD`, on which the form and the acolytes
         despawn;
       - an acolyte (29213/29214) drops item 98231 55 % of the time.
     - Instances keep integer lists (the fight list), cleared with the
       parameter. Setting a status from a script notifies every listener.
     - Java quirks kept:
       - The think task stops only with the temple's closing. A dead
         Andreas reads 0 %, so the Bloody's acolytes return every 2 s until
         Saturday, and the Normal's once more if he died above 20 %.
       - The Normal's guard threshold is never reset, so later weeks call
         fewer guards.
       - A priest's guards come outside the temple too. With an empty hate
         list, only the first guard comes.
       - Option 2, an option past 5, or a bare `TELEPORT_ME_TO` ejects the
         player. Eli's fee is taken silently at `adena >= fee`.
7. Limit shop: L-Coin shop and craft.
   - Done (E9.7a, 2026-11-03): the data, the lists, the store and clan
     shop purchases, and the resets.
     - `LimitShop.xml`, `LimitShopCraft.xml` and `LimitShopClan.xml` load
       as Java's three loaders do (62, 756 and 8 products).
     - `RequestPurchaseLimitShopItemList` sends shops 3 and 100 as
       `ExPurchaseLimitShopItemListNew` and craft (4) as
       `ExPurchaseLimitCraftItemList`, 350 a page. Each product carries what
       its account has left under its first limit, and craft carries its
       reset countdown and period start.
     - `RequestPurchaseLimitShopItemBuy` (shops 3 and 100):
       - the amount, inventory, level and request gates;
       - the account limit;
       - the ingredients (adena, items by enchant, honor coins, PC café
         points), all checked before any is taken;
       - the production and the result.
       A purchase holds a `PrimeShopRequest` for a second.
     - Account variables: every `account_gsdata` row now loads with the
       character and is written through on change.
     - The daily reset clears `LCSDailyCount*`, Wednesday's
       `LCSWeeklyCount*`, and the 1st's `LCSMonthlyCount*`. The DB rows go
       for every account; online accounts drop the three shops' production
       keys.
     - Java quirks kept:
       - Craft's list reads its counters by product id, and the shop and
         clan shop by production id.
       - The purchase result's remaining count leaves out the weekly limit.
       - An enchanted ingredient is taken by instances, once whatever the
         amount.
       - Craft's countdown says midnight for daily and monthly, though the
         reset is at 06:30. Weeks start on Sunday, all UTC.
       - VIP points were not added then; E11.4 adds them.
   - Done (E9.7b, 2026-11-03): `RequestPurchaseLimitCraftItem`, the special
     craft purchase.
     - The same gates as the store, then the account limit.
     - Ingredients:
       - a choice slot (`costN`) is paid with the item the client names:
         valid, enchanted enough, enough of it;
       - plain ingredients are counted unequipped;
       - currencies are counted as in the store.
     - The keep option: the succession item's enchant goes to the first
       production. The augmentation of the succession item (or the material
       item, if no succession item was named) goes too, for the adena fee.
       Both items are destroyed.
     - Each unit rolls its production over the accumulated chances. An
       `announce` production broadcasts `ExItemAnnounce` (special creation),
       and the inventory is resent.
     - The shop's ingredient check and take, gates, counters and one-second
       lock are now shared by both purchases.
       `give_item_with_earned_message_enchanted` returns the object ids it
       gave.
     - Java quirks kept:
       - The limit is checked by product id but counted by production id,
         so a product whose ids differ is never stopped by it. The result's
         remaining count reads the product id's counter.
       - A choice slot with no item named wants, and takes, every
         alternative.
       - Choice alternatives count toward the five kept ingredients, so the
         dragon weapons' adena fee is never loaded or paid.
       - The succession and material items are destroyed only when a
         succession item was named.
8. Collections.
   - Done (E9.8, 2026-11-03): the collection window.
     - `CollectionData.xml` loads in full (681 collections): the name,
       option, category, complete count and every slot's alternatives. An
       item with no template is dropped, as in Java.
     - The account's `collections` and `collection_favorites` rows load
       with the character. Rows of a collection no longer in the data are
       dropped. They are written through on every change; Java stores them
       with the character.
     - `EnterWorld` sends the real `ExCollectionInfo` for categories 1–7 and
       applies the option of every completed collection.
     - The eight client packets (0x1DD–0x1E4) are handled:
       - open (clears the target) and close;
       - the list, once until the window closes;
       - adding and removing favourites, and the favourite list;
       - the summary and the reward;
       - registration: the item checks, then the item is destroyed and the
         entry added. On completion `ExCollectionComplete`,
         `S1_COLLECTION_IS_COMPLETE` and the option follow.
     - Java quirks kept:
       - The duplicate-slot check reads only the collection's first entry,
         so a later slot can be filled twice and both count. The table is
         keyed by slot, so a relog folds them back to one.
       - The option applies at registration only when the count lands
         exactly on the complete count; the login restore uses "at least".
       - `ExCollectionInfo`'s enchant level is read from the flat list of
         alternatives at the entry's index.
     - Not ported: `AutoPeelRequest`'s block on opening the window, since
       auto peel is not ported. An index past the list sends enchant 0,
       where Java throws.
9. Subjugation.
   - Done (E9.9a, 2026-11-03): purge points, keys and the gacha.
     - `SubjugationData.xml` (nine purges, their hot times and monster
       points) and `SubjugationGacha.xml` (the items and rates) load.
     - `character_purge` loads and stores with the character.
     - The nine `*Purge` scripts are one `on_kill`, called beside the quest
       kill notification, because the script registry is built before the
       data. A kill with vitality adds the monster's points, doubled in the
       hot hours (UTC here). A full bar turns into a key, up to 40. The kill
       records the last category and sends `ExSubjugationSidebar`.
     - `EnterWorld` sends the real sidebar.
     - `RequestSubjugationList`, `RequestSubjugationGachaUI` and
       `RequestSubjugationGacha` are handled. The gacha takes keys and 20000
       adena each, then rolls Java's sliding bound per key.
     - Java quirks kept, through `PlayerPurgeHolder`'s getters:
       - The first kill in a category is lost, since its points read 0
         until the remaining keys are filled in.
       - The points are capped before a key is taken, so the overflow is
         lost.
       - After the gacha the points read 0, and stop growing, until the
         keys are spent.
       - The store writes the points before its read fills in the
         remaining keys.
   - Done (E9.9b, 2026-11-03): the ranking, its Sunday rewards, and Yand.
     - `PurgeRankingManager`:
       - It reads `character_purge` back from the DB, ranked by points plus
         keys × 1000000. Ties are broken by character id.
       - The first update runs once the global variables land, then every
         5 minutes from the next 5-minute mark.
       - On a Sunday (UTC), at most once a week (`PURGE_REWARD_TIME`), each
         category's top five get the category's item by mail (5 down to
         1, `SubjugationTopicHeader`/`Body`) and lose their row.
       - `RequestSubjugationRanking` sends the top five and the player's
         rank and points.
     - Yand (34327): the free entry into the Morgos barracks, then the
       scroll multisell. The account variable is cleared on the daily
       reset.
     - Java quirks kept:
       - The first update checks the rewards before any ranking is loaded,
         so a Sunday start mails nobody that week.
       - An online winner loses every category's points, not only the
         rewarded one.
       - A start on a 5-minute mark waits an hour.
       - Yand marks the free entry on the character, but the reset clears
         the account's, so the entry never comes back.
     - Divergence: the Yand reset deletes the rows of online accounts too,
       as the limit shop's reset does.
10. Enchant challenge points.
   - Done (E9.10a, 2026-11-03): the Essence enchant flow, which challenge
     points hook into. It resolves the enchant logic E4 deferred.
     - Scrolls: the cursed scroll types, `randomEnchantChance` (default
       50) and `isBlessed`, which lets a scroll with no item list take any
       weapon of its grade.
     - The `EnchantRate` effect (`ENCHANT_RATE`) adds to the chance of a
       graded item.
     - The target window answers with `ChangedEnchantTargetItemProbabilityList`
       and `ExChangedEnchantTargetItemProbList`. The support windows send
       the first. An unfit target clears and hands the scroll back.
     - `RequestEnchantItem`:
       - It is refused in a private store or a trade.
       - A cursed success takes a level off. Otherwise the step is the
         minimum, or the rolled range with `randomEnchantChance` percent.
       - Successes in the `Player.ini` announce range are broadcast,
         announced server-wide with `ExItemAnnounce` and fireworked.
       - A cursed failure goes one level down, like blessed-down.
       - A destroy pays the crystals of the item's enchant level
         (`getCrystalCount(enchant)`).
       - The messages are Java's, and cancel answers with an error result.
     - Essence's anti-autoenchant check is commented out, so the port's
       2-second guard is gone.
     - `DisableOverEnchanting` is `RequestEnchantItem`'s own clause again.
       The `enchantLimit` check in the validity is ungated, as in Java.
     - Java quirks kept:
       - A supported success adds one more level past the support's cap.
       - A cursed success has no floor at 0.
       - A missing scroll template leaves the request processing.
       - Removing the support always clears it.
       - The two rate lists share an opcode, and the base rate is
         truncated to a whole percent.
     - Not ported:
       - The worn armor's `ON_ENCHANT` skills, since equipped items' own
         skills aren't granted yet.
       - The destroy rewards: the dist's rows carry no `targetIds`, so Java
         loads none.
       - `BlackCouponManager`.
   - Done (E9.10b, 2026-11-03): the challenge points.
     - `EnchantChallengePoints.xml` loads: the 150-point cap, three
       recharges per option, the six fees, and three groups with their
       options and items. Unknown items are skipped.
     - `enchant_challenge_points` and `_recharges` load and store with the
       character. `EnterWorld` sends the real `ExEnchantChallengePointInfo`.
     - A destroyed item earns its group the points of its enchant level.
     - `ExRequestSetEnchantChallengePoint` arms an option, from a recharge
       held or by buying one with points, and resends the rates.
       `ExRequestResetEnchantChallengePoint` and cancel disarm it.
     - An armed option fires in `RequestEnchantItem`, within its range and
       under its chance:
       - over-up: a supported success steps +2;
       - protect: a failure keeps the level;
       - reset: a failure keeps the item at 0;
       - down: a failure keeps it one level down.

       The recharge is spent whatever the outcome.
     - `ExRequestEnchantFailRewardInfo` previews what a failure would leave.
       `ExRequestViewEnchantResult` resends the shortcut panel.
     - Java quirks kept:
       - The two chance options are shown but never rolled. The target
         window disarms them.
       - The failure preview reports the last failure's points as its group.
       - Buying at the recharge cap answers nothing but resends the rates.
     - Store: delete and reinsert, where Java replaces rows and never
       deletes. The component holds every row loaded, so the rows written
       are the same.
11. Henna potential.
   - Done (E9.11a, 2026-11-03): the potentials.
     - `hennaPatternPotential.xml` loads: one fee step (a booster plus
       10000 adena, 20 tries a day, +1 to +5 exp), three reset items, the
       exp of levels 1–30, and sixteen potentials, four to a slot.
     - `character_potens` loads and stores with the character. The
       potentials are the character's, not the class's.
     - `NewHennaList` sends the real potentials, daily counters and reset
       items.
     - Select, enchant, unlock a step, the unlock's prob info and the
       daily-count reset are handled. Each slot's potential skill applies
       at its active step, session only, at login, on a class switch and
       on every change.
     - The daily reset clears the daily count.
     - Java quirks kept:
       - Unlocking a step is free and always succeeds.
       - The daily reset never clears the resets bought, so the panel's
         reset counter only grows.
       - Stored rows fill the slots from the front, whatever their slot
         number.
       - At level 30 the exp tops out and the step reads full, but the
         skill moves only at the next re-apply.
   - Done (E9.11b, 2026-11-03): dye composition and the mission hook.
     - `hennaCombinations.xml` loads: each dye's compositions, their
       material, adena and chance, and the success and failure dyes.
     - `RequestNewHennaCompose` picks the dye's combination (the client's
       items first, then any held), charges it, and on `Rnd.get(0, 100)`
       under the chance swaps the slot's dye. `NewHennaList` follows.
     - `RequestNewHennaComposeProbList` lists each worn dye's materials and
       chances.
     - Each potential enchant counts toward the `enchanthenna` missions.
     - Java quirks kept:
       - The prob list's count is `available - empty`, not the number of
         dyes listed.
       - The client's items are refused only when both are given and
         neither is the combination's.
       - A composed dye goes through `removeHenna(slot, false)`: no refund,
         but the deletion message.
12. Elemental spirits, including their damage terms.
   - Done (E9.12a, 2026-11-03): the spirits themselves.
     - `ElementalSpiritData.xml` loads: four elements, stages 0–5, each
       stage's levels, evolution items, absorb items and extract item.
     - `character_spirits` loads with the character and stays dormant until
       `initElementalSpirits`: at enter-world from level 40 past the first
       class, on reaching the third class, through `ExRequestClassChange`
       into the third class group, and from Svein (`AttributeMaster`).
       Spirits never initialised leave the table alone on save.
     - A first init makes four stage-1 spirits with fire active.
     - The spirit stats (`ElementalSpiritAttack`/`Defense`, `SpiritExpModify`
       and the critical pair) and `UserInfo`'s ATT_SPIRITS block.
     - The spirit window, the characteristics window and its reset.
     - Java quirks kept:
       - The characteristics window spends each amount against what the
         ones before it left.
       - `changeElementalSpirit` sends the attack type once per spirit.
     - Not kept: Java's re-read of the table on a repeat init (the port
       keeps the live state), and the 4 s delay on the loaded spirits'
       window update.
   - Done (E9.12b, 2026-11-03): spirit exp, extract and evolution.
     - npc templates carry `element` and `attributeExp`. A kill feeds the
       spirit of the element that beats the npc's: `attributeExp * damage
       / totalDamage` times the spirit exp bonus, in the npc's instance,
       while any spirit is active. Solo it closes the living-attacker
       block; in a party every rewarded member gets it.
     - `ElementalSpirit.addExperience` with its level-up, lines, window,
       attack type and `UserInfo`; the `AddSpiritExp` items (9300).
     - The absorb, extract and evolution windows and requests.
     - Java quirks kept:
       - The party branch uses the damage of the attacker that opened it
         for every member's spirit exp.
       - Extraction counts the previous level's cap on top of the exp,
         drops a level, and resets the exp to the cap of the level below
         the new one. In battle it is refused with the evolve line.
       - A seed's extract window throws in Java's writer and is not sent.
   - Done (E9.12c, 2026-11-03): the spirit damage.
     - `Creature.reduceCurrentHp`'s spirit block. A player with an active
       spirit rolls `calcSpiritElementalCrit` and adds
       `calcSpiritElementalDamage` to every hit but a reflected one. Against
       a player it uses the PvP formula; against anything else, the PvE one
       by element (an npc of the active element defends with 100).
     - Essence's order: the damage-taken stats, then the spirit damage,
       then `DAMAGE_LIMIT`. Salvation capped first.
     - `Player.sendDamageMessage`: the spirit-critical line, and the
       attribute-damage line in place of the plain one when there is
       spirit damage.
     - The attack-time switch: a playable's hit on an elemental monster
       moves its player to the element that beats it.
     - Java quirks kept:
       - The switch compares the active spirit with the monster's element,
         not the one it switches to, so every hit on that monster switches
         again and resends the attack type and `UserInfo`.
       - Falling, drowning and damage zones make the player their own
         attacker, so an active spirit adds PvP spirit damage to them. A
         fall can then go past its `hp - 1` cap.
     - Fixed from E9.12b: an npc with no `element` is `NONE`, not Java's
       null. `StatSet.set` drops the null and `getEnum` falls back to
       `NONE`, so nothing throws and kill rewards run to the end.
     - The spirit missions are inert, as before: no row sets `kind`, so
       Java registers no listener and `OnElementalSpiritUpgrade` has no
       reader.
13. World exchange.
   - Done (E9.13, 2026-11-03): the whole exchange.
     - `WorldExchange.ini` loads. At boot the `world_exchange_items` rows
       and the `EXCHANGE` items load. Expired rows settle: a registered one
       starts its return period, and a sold or expired one has its item
       destroyed. The status check then runs every
       `BidItemsIntervalStatusCheck`.
     - The item list (by category, or by item ids, which files the ids under
       the category), the sorts, the 100-a-page paging and the 399 cap.
     - Registering: `price × AdenaFee` adena. The whole stack moves as
       itself; part of one moves as a new plain item.
     - Buying for L2 coins: the item moves to the buyer, the seller gets a
       sold copy and the sell alarm. The settle list and its three actions:
       cancel, take the coins less `LCoinFee`, take back an expired item.
     - The average price, the total list, the login sell alarm, and
       `ExBRVersion` with the exchange on.
     - Listing rows are written through, or under `DBLazy` stored at
       shutdown. Item rows are always written through: the listed item, the
       seller's copy, an item handed back, an item destroyed.
     - Java quirks kept:
       - The ten-listing limit never fires (it measures the status map,
         always 3).
       - `getNextId` post-increments from the highest loaded id. The first
         listing after a restart therefore replaces that row and, if still
         listed, that listing, whose item stays behind unreferenced.
       - The category check comes after the item has left the inventory. An
         item listed before the client sent its category is lost, and no
         inventory update goes out.
       - The per-piece price is paid once for the whole stack.
       - The fee and the buyer's coins come off with only the count packets.
         The buyer gets an inventory update removing the seller's copy. The
         obtained line counts the whole merged stack.
       - An expired listing loaded at boot gets a fresh return period held
         in memory only, so it restarts every boot.
       - Localised name sorting never happens. Java loads
         `ItemNameLocalisation.xml`, but the datapack ships
         `ItemNamesLocalisation.xml`.
     - Not kept:
       - The 30-minute `DailyResetManager.onSave` store under `DBLazy` (the
         port has no such task); shutdown still stores.
       - A zero coin payout (price 1) adds nothing, where Java adds a
         zero-count coin.
     - Fixed beforehand (94a58cec1): a character's load and save touch only
       the character's own item locations. A sender's mail attachments had
       been loading into their inventory.
14. Resurrection by payment (`Die`'s payment block, `RequestRestartPoint`
    type 9).
   - Done (E9.14, 2026-11-03): the whole system.
     - `Player.ini`'s payment block loads: two free resurrections a day,
       then L2 coins or adena by level bracket and the day's count, each
       with its share of the lost exp.
     - A player's `Die` carries the free ones left, or the adena and L2 coin
       prices and percents, scaled by `ResurrectionFeeModifier`.
     - `RequestRestartPoint` type 9 reads the optional item: a free one
       revives with all the lost exp, a paid one takes the fee and gives
       back its percent. Both teleport to town.
     - The daily reset clears `RESURRECT_BY_PAYMENT_COUNT`.
     - `do_revive` does nothing for a living player, as Java's.
     - Java quirks kept:
       - The bracket is the first level the character has not reached, or
         the last: a level-60 character pays the level-75 prices.
       - A count with no price row throws in Java: the request does nothing
         and the window shows 0 and -1. A bracket with no rows answers "Not
         enough items."
       - Each revives first and teleports, then the switch's tail marks a
         pending revive and teleports again. On arrival the revive no-ops,
         so the pending flag stays set.
       - A paid one has no `break` and falls into type 25, as does type 9
         with the payment off or an empty price list (which charges
         nothing and leaves the player dead for the tail's revive). In a
         timed hunting zone that goes to the zone's exit.
       - An exception in the `Die` block's adena pair skips the L2 coin pair.
     - Not kept: the restored exp skips `ON_PLAYABLE_EXP_CHANGED`, as the
       clan hall and castle restores already do.

Each one replaces its E4 stub.

### E10 — Optional systems that ship on (5–6 weeks)
Relics, Aden laboratory, random craft, achievement box, prison and orc
fortress, in that order:
1. Relics (dolls): account-scoped relics and relic collections, their
   skills, options and combat power. In three batches: (a) the data, the
   storage, the login and the window's read-only half; (b) summoning, by
   category and by coupon; (c) compounding, upgrading and the exchange.
   - Done (E10.1a, 2026-11-03): the relics at login and the window.
     - `RelicSystem.ini` loads. `RelicData.xml` and
       `RelicCollectionData.xml` load only with `RelicSystemEnabled`.
     - The account's `relics` and `relic_collections` rows load with the
       character; rows of a relic or collection no longer in the data are
       dropped.
     - At login each relic family gives its best member's skill, unstored.
       Every complete collection applies its option. The relic and relic
       collection combat power go into `ExItemScore`.
     - `EnterWorld` sends `ExRelicsList` and `ExRelicsCollectionInfo` with
       the system on.
     - The window: opening it (the active relic, the list, the compound
       points), the active relic, the summon list and the summon and
       compound chances.
     - Java quirks kept:
       - The login gives each family's skill relic by relic, at the level of
         the family's last relic by id.
       - The active relic stores its first skill at its level plus one,
         whatever the family's best is, and sends no skill list.
       - Nothing ever sets a relic's index to 300, so no relic is ever
         unconfirmed.
       - Collection 74 is in the file three times; the last one stays.
       - A compound-chance grade with no relic (NONE, MAX) sends nothing.
     - Not kept:
       - Java's class switch drops every relic skill until the next login;
         the port's keeps them, as it keeps the other unstored skills.
       - The relics of a grade come in id order where Java's hash set has
         none, and the active summon categories in file order.
   - Done (E10.1b, 2026-11-03): summoning.
     - `RelicCouponData.xml` loads with the system on: 346 of its
       353 coupons.
     - The window summons by coupon and by category, and the bag coupon
       handler summons. Each relic counts up or joins at level 0, registers
       in the collections that want it at its level, and gives its family
       skill. A completed collection is announced and applies its option.
     - The window's summons store the relics. The logout and the shutdown
       store the relics and the collections.
     - The summon request lasts until the window closes; it counts as an
       open request for Sayune.
     - The coupon chances in `RelicsProbList`.
     - Java quirks kept:
       - Four nested-`chanceGroups` coupons do not load. A chance-roll
         coupon's chances are empty.
       - A grade coupon takes a grade when a roll of 100 beats its chance.
       - The "registered" check compares the relic id with collection ids,
         so a relic whose id names one of its collections skips the
         collection update from its second summon on.
       - Only the last collection wanting the relic is checked for
         completion.
       - The bag coupon neither stores nor lists, and checks a limit of 100
         whatever `RelicUnconfirmedListLimit` says.
       - The announce is off with `RelicAnnounceOnlyABGrade` on (the Java
         default; the dist sets it off).
     - Not kept:
       - A chance-roll coupon loops forever in Java, and a grade with no
         relic throws; the port ends the summon with the coupon spent.
       - The announce always names the player; there is no "announce
         disabled" client setting.
   - Done (E10.1c, 2026-11-03): compounding, upgrading and the exchange.
     - A compound pays the grade's fee per four relics, spends the
       ingredients, rolls a relic of the next grade or the same one, and
       adds a point to the grade's exchange slot.
     - A guaranteed compound spends the slot's points (165 /
       `RelicGuaranteedCompoundLimit` an attempt) on relics of the next
       grade.
     - An upgrade pays the enchant fee and rolls the ingredient count's
       chance to raise a relic below +4, then gives the family skill at the
       new level.
     - The exchange reports a slot; confirming a full one empties it.
       Completing a compound sends the item list.
     - Java quirks kept:
       - Each next-grade weight is at least 1 and the sum is capped at 100,
         so every common and enhanced compound succeeds.
       - The compound's screen message reads "failed" when the successes
         outnumber the failures. Its announce goes to the player only.
       - Compounds give no family skill until the next login.
       - A guaranteed compound lists a held relic's count plus one.
       - An upgrade can spend the upgraded relic as its own ingredient, and
         sends "Not enough adena" twice.
       - A full exchange slot empties and gives nothing.
2. Aden laboratory.
   - Done (E10.2, 2026-11-03): the laboratory, in one batch.
     - `AdenLaboratory.ini` loads (the fees). `AdenLaboratoryData.xml` loads
       only with `AdenLabEnabled`.
     - The `aden_laboratory` rows load with the character and are stored
       with every save. Enter world gives the normal skills up to the page
       being played, and every confirmed special and incredible stage's
       skills.
     - The window: the boss list, unlocking a boss, the boss info, the
       normal game (slot and card play), the special game (slot, chances,
       draw and confirm) and the incredible enchant, each with its fees.
     - Each page's skills start their passives, and the special and
       incredible combat power goes into `ExItemScore`.
     - Relic fix (E10.1): a relic family skill now starts its passive stats
       when given, not only at the next login.
     - Java quirks kept:
       - A malformed page ends the whole file's parse. A normal page reads
         no combat power and no secondary skill.
       - A new character holds the first page's skill.
       - A fee item at an index the list lacks, or that the player does not
         hold, is not charged.
       - A normal success on an earlier page gives its skill again and
         resets the card count, without moving the page. The last card
         always succeeds.
       - The combat power counts each special page's first confirmed option
         only, and is not sent until the next `ExItemScore`.
       - Confirming a special page charges and moves on even with nothing
         drawn.
       - The incredible page is page 25, option 1, with no level cap: past
         the last stage the chance is 0.
       - Each stored row carries every boss's option strings.
     - Not kept:
       - A disconnect before enter world stores nothing, where Java would
         store the defaults over the rows.
       - The character delete leaves the rows, as it does every other
         character table.
3. Random craft.
   - Done (E10.3, 2026-11-03): random craft, in one batch.
     - `RandomCraft.ini` loads. `RandomCraftExtractData.xml` and
       `RandomCraftRewardData.xml` load whatever `RandomCraftEnabled` says;
       `DropRandomCraftMaterials` off drops materials 92908–92919 from every
       NPC drop list.
     - The `character_random_craft` row loads with the character and is
       stored with every save, the entering session's included. Enter world
       sends `ExCraftInfo` with the system on.
     - The window: extraction for points and its fee, the refresh (a full
       point and the fee for five rewards, the locked kept a refresh less,
       and Sayha's Blessings after a full point is earned), the make, slot
       locking for L-Coins, and the slot chances.
     - Rewards come from a server-wide shuffled deck, reshuffled at its end.
       A rare make is announced server-wide.
     - `ModifyCraftPoints` (the craft point skills).
     - Java quirks kept:
       - Four rewards or fewer load none.
       - A character with no row has an empty list; once stored, five
         slots, the unset ones item 0 with 20 refreshes left.
       - A refresh sends `ExCraftInfo` before and after spending its point,
         and never draws an item the list shows, even in a slot being
         replaced.
       - A make on a list shorter than five takes the fee and then throws,
         leaving the request held: the refresh, the make and the extraction
         do nothing until the next login. A make on an item 0 slot gives
         nothing.
       - Locking ignores a held request, and locking a locked slot charges
         again without resetting its count.
       - The extraction sums its points and fee in `int`, wrapping, and
         destroys an item with no extraction row for nothing beside others.
         `ExCraftInfo` goes out twice on success, and on a failed fee.
       - The slot chances answer with the system off, and truncate the
         chance to a whole percent.
       - `ModifyCraftPoints` adds points with the system off.
     - Not kept:
       - Java loops forever when no reward beats the roll, or every reward
         is listed; the port leaves the slot as it was, or unfilled.
       - The extraction destroys in object id order, where Java's hash map
         has its own.
4. Achievement box.
   - Done (E10.4, 2026-11-03): the achievement box, in one batch.
     - `AchievementBox.ini` loads. With the box on, the `achievement_box`
       row loads with the character and is stored with every save, and enter
       world sends `ExSteadyBoxUiInit`.
     - Points: a solo kill with the vitality rate and a party member's kill
       share earn a monster point; a legitimate PvP kill a PvP point with
       `EnabledAchievementPvP`. At the target a 2, 6 or 12 hour box drops
       into the first free slot.
     - The window: loading it (finishing a box past its time), opening a
       box, skipping the wait for L-Coins, taking the reward, and buying
       slots 2 to 4 (100,000,000 adena, 2,000 and 8,000 L-Coins).
     - Java quirks kept:
       - Nothing schedules the opening: a box finishes only when the window
         loads after its time.
       - A PvP kill is checked before it counts, so the box comes with the
         kill after the target, which adds nothing. Points held while every
         slot is full stay at the target.
       - Opening marks even an empty slot pending, and restarts a box ready
         for its reward; one box opens at a time.
       - Skipping charges the L-Coins the client names, for any owned slot
         in any state, and leaves another slot's timer running.
       - A reward is read for any slot of the list, owned or not.
       - `ExSteadyBoxUiInit` casts the time left to `int` before dividing,
         so with nothing opening it carries the wrapped epoch.
       - The PvP season ends on the 1st at 6, keeping the current minutes
         and seconds (UTC here, as the port's other calendars).
       - A restored slot 1 that is locked reads as available; an unknown
         ordinal ends the slots.
     - Not kept: with the box off and PvP points on, Java throws on every
       PvP kill; the port adds nothing.
5. Prison.
   - Done (E10.5, 2026-11-03): the Underground Labyrinth, in one batch.
     - `Prison.ini` loads; the prison ships on (`Enable = true`, with
       `PKsForZone1`/`2` at 500 and 1,500).
       `prison.xml`'s `PrisonZone` loads with its arena and peace zones.
     - Sentencing: a karma kill past `ReputationForZone1`, or with more than
       `PKsForZone1` kills, sentences to zone 1 or 2 and sends the killer to
       the entrance; a lesser one is warned. At character select a PK held
       or stored comes back at the entrance, and one with neither is
       sentenced there.
     - The zone: a prisoner entering starts the minute beat and is announced
       on every screen; one leaving is sent back in; anyone else entering is
       sent to zone 1's release point. The beat ends in the release: the
       zone's reputation (capped by `MaxReputation`) and the release point.
     - `RequestPrisonUserDonation` pays the zone's donation bail for the
       release; `RequestPrisonUserInfo` echoes its values.
     - The guide Robin (out to Aden, Marks of Repentance, L-Coins), the
       labyrinth's monsters' marks, the shutdown's `prisoners` rows.
     - A prisoner is refused the teleport list, the quest teleport, the
       timed hunting zones and the Escape effect.
     - Java quirks kept:
       - `restorePrisoners` is never called: a row is read only at its
         character's select, and the shutdown replaces the table with the
         prisoners held, dropping the rest.
       - The sentencing can sentence twice; the later wins.
       - The Marks of Repentance never buy the release: none or 100 and up
         are refused, fewer can't pay 100.
       - The donation and the L-Coin release ask for no sentence: a released
         prisoner pays and is sent out again; a character never sentenced
         pays the guide for nothing.
       - The prisoner's entry is broadcast to every player online.
     - Not reached: the olympiad match-making refusal (the port has no
       `OlympiadMatchMaking`) and the `.offline` commands' (none here).
6. Orc fortress, in four batches: the battle (E10.6a), the flag
   (E10.6b), the capture (E10.6c), then the owner's timers and the
   fortress's NPC scripts (E10.6d: `FortUpdater`'s blood oath and the
   168 h `MAX_OWN_TIME`, scheduled at the load; GateKeeper 34146 and
   LogisticOfficer 34148; `RunnersOrcs`).
   - Done (E10.6a, 2026-11-03): the battle.
     - `OrcFortress.ini` loads. The `fort` row loads at boot; with the
       fortress on, its battle is set for the next `OrcFortressTime`.
     - The countdown: the preparation NPCs spawn at the load; the last 20
       minutes show on every HUD, with the 20, 10, 5 and 1 minute and 30
       and 10 second messages to the owning clan.
     - The battle: the gate (23170012) opens, the owner's NPCs go, the
       orcs, runners, inner guards and Jeras's guards spawn with their
       battle respawns, the owner's online members are the defenders, and
       every player gets the HUD and the "Seal the Seal Tower" message.
       The flag sentries Greg come 20 minutes in, without respawn.
     - The battlefield (`fortress_siege.xml`'s `SiegeZone`s, now loaded,
       each fortress's by its id) is a combat zone while the battle runs:
       `ZoneId.PVP`, the combat zone messages and the exit flag.
     - The end, 30 minutes in: everything spawned for it goes, respawns
       stopped; everyone on the battlefield not of the owning clan goes to
       town; the gate closes and the owner's NPCs return. A login during
       the countdown or the battle gets the HUD.
     - `Spawn.setRespawnDelay`/`stopRespawn` over a spawn group are
       `World::spawn_respawn_overrides`, read at spawn and at respawn.
     - Java quirks kept:
       - The battle is set once, at the load: the fortress fights once per
         server start.
       - The preparation NPCs spawn at the load, whatever the time left.
       - The countdown and start messages go to the owning clan only, as
         no clan can register for this fortress.
       - The HUD clock is the epoch millis cast to `int`, then divided.
       - The Greg message goes out over the fortress area even after the
         battle has ended.
       - The end stores a siege date three hours on that nothing reads.
     - Not kept: the time is UTC, as the port's other calendars; the
       battlefield sets no `ZoneId.SIEGE` or `NO_SUMMON_FRIEND`; no fame
       task (`FortressZoneFameAquirePoints` is 0 on this dist).
   - Done (E10.6b, 2026-11-03): the Combat Flag (93331),
     `game_loop/siege/combat_flag.rs`.
     - `GregSentry`: a killed Greg drops a flag, reserved for the killer,
       while fewer than three are out, and the flag remembers its Greg
       group.
     - The pickup: one flag a player, only while the battle runs (else
       "The fortress battle of … has finished"). The flag goes on, with
       Flag Display, Remote Flag Display, Fast Run, Flag Bearer and the
       class's flag power for a holder whose clan is level 4 or more; the
       owning clan is told who took it.
     - Losing it: at death (in place of the item drop), at logout and at
       the next login. Inside the battlefield the flag is dropped: skills
       off, flag destroyed, its Greg group back without respawn, one fewer
       out. The end of the battle takes every worn flag, gives the
       holders' clans Orc Fortress Owner (52016), and the flags on the
       ground decay.
     - The holder can't change gear, be disarmed, mount (any flag in the
       bag), use a gatekeeper, be summoned, or `/unstuck`; a pet never
       lifts a flag.
     - Java quirks kept:
       - A clanless player carries a flag, without the skills; a mounted
         one takes it unworn, and the clan is still told.
       - Death, logout or login outside the battlefield only destroys the
         flag: no Greg returns, the count stays, and a dead holder keeps
         the skills and the flag state until they log out.
       - A flag decaying on the ground never frees its place in the count.
       - Leaving the battlefield keeps the flag (`SiegeZone.onExit` only
         reaches it for a holder of the old ward, 9819).
       - The end stops at the first clanless holder (the clan buff's loop
         throws), and the battle stays in progress until a restart.
       - A Greg group comes back whole, beside any of its sentries alive.
     - Not kept: the flag's own `<skills>` list (the port grants no
       equipped item's skills); the `GREG_SPAWN` variable lives in memory,
       so after a restart a flag falls back to the bottom-right group;
       flag skills the skill book stored are scrubbed at login.
   - Done (E10.6c, 2026-11-03): the capture,
     `game_loop/siege/fort_capture.rs`.
     - Skills' `startEffects` are built and applied when a cast starts
       (`Skill::start_effects`).
     - The flagpole (static object 23170500) can be clicked and targeted,
       and a cast can resolve to it.
     - `CanTakeFort`: alive, uncursed, the battle running, a clan of level
       4 or more, aimed at the flagpole; every failing line is sent.
     - `TakeFortStart` tells the owning clan who is raising the flag.
       `TakeFort`, in the battlefield while the battle runs, drops the
       flag, mails the raiser 30,000,000 adena ("Orc Fortress") and gives
       the clan the fortress.
     - `Fort.setOwner`: the old owner loses `LooseFortPoints` reputation,
       its leader's wyvern and the residential skill; the new owner gains
       `TakeFortPoints`, Orc Fortress Owner (52016) and the fortress in
       its clan info (`PledgeStanding.fort_id`), everyone hears the
       victory and the clan hears "Siege_Victory"; the battle ends. The
       row stores the owner and `lastOwnedTime`; members logging in get
       the residential skill.
     - Java quirks kept:
       - The condition's "requirements are not met" line comes twice.
       - A clan holding a castle takes nothing ("The rebel army recaptured
         the fortress"), but the old owner has already lost it.
       - The owner taking its own fortress loses and regains it.
       - The mail is paid even when the change of owner fails.
     - Not kept: the change of owner follows the flag drop at once (Java
       hands it to another thread); a clanless caster gets the generic
       refusal (Java's condition throws); no supply level, functions or
       envoys (fortress 122 has none); `StaticObjectClick`'s second-click
       signboards and maps.
   - Done (E10.6d, 2026-11-03): the owner's timers,
     `game_loop/siege/fort_updater.rs`, and the fortress's NPC scripts.
     - `FortUpdater`: every `FortressPeriodicUpdateFrequency` minutes (360)
       the owner's clan gets `FortressBloodOathCount` Blood Oaths (0 on
       this dist; the row is still written); every hour, an owner past
       `FortressMaximumOwnTime` (168 h) loses the fortress. The load
       resumes the period where it was, or removes an owner already past
       the limit a minute later; a new owner restarts both, no owner
       stops them.
     - `GateKeeper` (34146) and `LogisticOfficer` (34148): anyone not of
       the owning clan gets `noclan.html`.
     - `RunnersOrcs`: an orc guard (22175–22181) spawning goes for the
       Flag of Aden (18397) in sight; an orc (22164–22181) seeing a player
       turns on every player within 800.
     - Java quirks kept: the owning clan's members get no window from the
       gatekeeper or the officer (the scripts return null and stand in
       for the NPCs' own chat), so the scripts' `34146.html` and
       `34148.html` never show; an orc seeing one player turns on all of
       them.
     - Not kept: the contracted fortress's castle fee and supply level
       (fortress 122 never contracts); the clan's in-memory Blood Oath
       count (the database adds to its own; nothing on this dist reads
       it); the orcs' commanded attack sets the hate to 1,000,000 (the
       port's `seed_attack`) where Java adds 999,999.

### E11 — Optional systems that ship off (5–6 weeks)
Ranking, damage meter, hunt pass, VIP, magic lamp, training camp, attendance,
captcha, store/revenge history, and the mable/gacha/Balok events, in that
order:
1. Ranking (`RankManager`, which Java starts unconditionally), in four
   batches: (a) the character ranking, its crown, chat tier, window and
   history; (b) `RankingSkillBonuses`; (c) the other lists, in two: (c1)
   PvP and clan, (c2) olympiad, hero and pet; (d) `RankingPowerManager`'s
   buff zone.
   - Done (E11.1a, 2026-11-03): the character ranking,
     `game_loop/upkeep/ranking.rs`.
     - `RankManager`'s character list: read from `characters` once the
       clans are in and every 30 minutes; access level 0, above level 39,
       seen in the 30 days before the start, by exp then online time, the
       first 500, each with its race and base-class place.
     - The crown in UserInfo and ExCharInfo (1 for the server's first, 2
       for a race's first) and `CreatureSay`'s rank tier (top 10, 50, 100).
     - The window: `RequestRankingCharInfo`, `RequestRankingCharRankers`
       (all, race, clan, friends and class; the top or around the
       requester) and `RequestRankingCharHistory`.
     - `RankingHistory`: each character store writes the day's rank and
       exp and drops days past seven; the window reads them back, stored
       first on the first read, then kept for the autosave interval.
     - Java quirks kept:
       - The 30 days count back from the server's start.
       - The snapshot list is the main list itself: every rank change
         shown is nil.
       - The lists write every ranker past the count they announce (150,
         or 100 for a race or a class).
       - Around the requester the count is one short past the tenth
         place, and the server tab gives every row the requester's own
         snapshot ranks.
       - The friends tab counts the requester whether ranked or not.
     - Not kept: ties past the online time go to the lower character id
       (MySQL leaves them unordered); `OlympiadHideNames` (false here) is
       not read; `ExRequestNewInvitePartyInquiry`'s rank grade waits for
       that packet.
   - Done (E11.1b, 2026-11-03): `RankingSkillBonuses`, at login.
     - The server's first gets its buff (60003) and the three bonus
       passives, the 2nd–30th theirs (60004) and two, the 31st–100th
       theirs (60005) and one; the first is also sent the buff zone NPC's
       reuse time (`ExRankingBuffZoneNpcInfo`).
     - A race's first gets its race's buff and the race passive (60015); a
       race's first three get the race's Worthy Warrior transformation (the
       Death Knights', Assassins', Vanguards' and High Elf women's own).
     - The skills are unstored (`OptionSkills`); each login first takes the
       ranking buffs and passives off.
     - Java quirks kept: the Sylphs' and High Elves' race buffs and the
       transformation skills are not taken off at login; the skills come
       after the enter-world skill list.
   - Done (E11.1c1, 2026-11-03): the PvP and clan lists.
     - Java's total kills and deaths (`characters.kills` / `.deaths`) are
       now kept: a kill counts for every PvP or PK kill of a player, a
       death for every death to a player (self-kills and arena deaths
       too); both load and store with the character.
     - The update also reads the PvP list (the same characters by total
       kills, then online time; points are the PvP kills; the race place
       is the exp one) and the clan list (clans not being dissolved whose
       access-level-0 leader is still in them, by clan exp, the first
       500).
     - `RequestPvpRankingMyInfo`, `RequestPvpRankingList` (all, race,
       class, clan, friends; the top 150 or 100, or around the
       requester), `RequestPledgeRankingMyInfo` and
       `RequestPledgeRankingList` (the top 150 or around the requester's
       clan, with each clan's member count now).
     - Java quirks kept: the snapshot is the main list, so ranks never
       change; the window around the requester is ten above and nine
       below; a tab past 4 or a race past Java's enum sends nothing; the
       clan list's names are the table's, the PvP list's the clans' now.
     - Not kept: ties go to the lower character or clan id.
   - Done (E11.1c2, 2026-11-03): the olympiad, hero and pet lists.
     - The update also reads the olympiad list (every noble by this
       cycle's points, with its hero counts), the heroes (the crowned, of
       access level 0, with last cycle's record; only while there are
       heroes) and the pets (evolved, above level 39, of owners ranked as
       characters are, by pet exp).
     - `RequestOlympiadMyRankingInfo` (the noble's place in its base class
       this cycle and last, read from the tables as Java does),
       `RequestOlympiadRankingInfo` (the server's top 100, a class's top
       50, or around the requester), `RequestOlympiadHeroAndLegendInfo`,
       `RequestPetRankingMyInfo` and `RequestPetRankingList`.
     - Fixed on the way: a new crown no longer deletes the old heroes'
       rows; they are uncrowned (`played = 0`) as in Java, and the boot
       loads every hero's count, so a hero crowned again counts on.
     - Java quirks kept: a hero of a vanished clan or a pet without pet
       data ends its list; the olympiad top lists' previous rank is
       always 1 and the my-info cycle never above 0; the pet tabs never
       find the requester, the class tab writes no count and the friends
       tab sends nothing; the olympiad list ends before its count when
       empty.
     - Not kept: the date in the olympiad my-info is UTC, like the port's
       other dates; pet names are read from `pets` at each update rather
       than from a cache filled at start.
   - Done (E11.1d, 2026-11-03): `RankingPowerManager`, Leader's Power,
     `game_loop/upkeep/ranking_power.rs`.
     - `RequestExRankingCharSpawnBuffzoneNpc`: 20,000,000 adena in a peace
       zone, out of a store, past the 12-hour cooldown. It stores the place
       and the cooldown as global variables, leaves a clone of the player
       and a Leader Statue (18485) for 12 hours, and tells every player.
     - The clone (Java's `Decoy`) is drawn as the player's `ExCharInfo` at
       its own id and place; it shares the static objects' region index.
       Every 10 seconds it gives Leader's Power (52018) to the players
       within 300 who have held theirs for over a minute, and sometimes
       waves.
     - `RequestExRankingCharBuffzoneNpcPosition`: the place, with the
       cooldown for the server's first.
     - New `DbCommand::DeleteGlobalVariable` for
       `GlobalVariablesManager.remove`.
     - Java quirks kept: the request does not check the rank; the
       server's start clears the cooldown and the place.
     - Not kept: the clone's status update at its spawn. Java draws the
       clone from the leader's live `Player` object; here it is drawn from
       the leader while online and from a snapshot taken at the spawn
       otherwise.
2. Damage meter (`DamageMeterManager`, on in this dist's
   `Custom/ClientUiFeatures.ini`).
   - Done (E11.2, 2026-11-03): `game_loop/upkeep/damage_meter.rs`, state
     in `model/damage_meter.rs`, packets in
     `server_packets/damage_meter.rs`.
     - `ClientUiFeaturesConfig`: `ClientUiFeatureFlags` and
       `DamageMeterStopDelay`. `EnterWorld` sends `ExUiFeatures` after
       `ExEnterWorld` when the flags are not 0.
     - `EX_DPSVR` (`RequestEx2Packet`): the version-2 subscribe (sub-opcode
       0x11, ten bytes). It is also the heartbeat, the reset and the close.
       Other EX2 requests are dropped, as in Java.
     - Each player's meter holds 8 roster slots (the viewer and their
       party, each with a pet and a servitor source), the live fight, the
       last 8 closed fights and the overall total. A fight closes after 5
       quiet seconds; a minute without a heartbeat closes the meter; data
       clears 30 minutes after the last fight; a logout drops it all.
     - `onDamage` runs after the attacker's damage message in
       `apply_physical_damage` and in the door path, for a playable
       attacker. It feeds every recording meter in the owner's party.
     - Rows are keyed by display id, level and sub-level. `DamageHit` and
       `SkillHit` now carry the skill's level and sub-level, and the
       skill-damage path passes them beside `quest_attack_skill`.
     - `ExDamageMeter` (0xFE:0x114 sub 0x0F, version 2) is
       `MeterData.write` byte for byte: roster, segments, totals (merged
       pets on option 1), the tooltip's 9 rows and the detail's 25.
     - Not kept: Java's push task runs from the manager's start; here it
       starts with the first subscribe, before which it has nothing to do.
       Java's rows and target totals sit in hash maps; here they keep
       first-hit order, so equal damages sort the same way every time.
3. Hunt pass (`HuntPass`, off in this dist's `HuntPass.ini`).
   - Done (E11.3, 2026-11-03): `game_loop/character/hunt_pass.rs`.
     - `HuntPassConfig` and `HuntPassData` (`data/HuntPass.xml`, loaded
       only with the pass on; a step whose free item is missing is
       dropped).
     - The account's `huntpass` row loads with each character into a
       `HuntPass` component and is upserted with every save; `EnterWorld`
       sends `HuntPassSimpleInfo` and sets the season's end (`DayOfMonth`
       at 6:30, the clock's seconds kept).
     - A kill that earns exp adds a point (two in a timed hunting zone),
       on the solo path beside the PC café points and on the party path
       beside the achievement box; every `PointsForStep` points is a step
       and raises the reward alert.
     - The five requests (0xD0:0x225–0x229): the window, one claim, claim
       all, the premium track (91663 ×3600, not in the season's last half
       hour) and the Sayha's Grace sustention toggle (35,000 vitality and
       time left). Sustention points pay minutes; while it is on,
       `updateVitalityPoints` does nothing; a task turns it off when the
       time runs out.
     - The daily reset on `DayOfMonth` deletes every row and zeroes the
       online passes (new `DbCommand::DeleteAllHuntPass`).
     - Java quirks kept: listed at the top of the module (per-character
       copies of the account's pass, the server-wide season end set at
       load, the refused `setRewardStep` that the reset hits, the premium
       bought again at full price, the account check counting offline
       shops, the sustention restart and logout charging nothing).
     - Not kept: Java stores the row at load, after a claim and at the
       reset; here the next save writes it. With the pass off, Java's
       claim and premium requests throw, the premium one after taking the
       price; here they do nothing.
4. VIP (`VipManager`, off in this dist's `Custom/VipSystem.ini`).
   - Done (E11.4, 2026-11-04): `game_loop/character/vip.rs`.
     - `VipSystemConfig` and `VipData` (`data/Vip.xml`, tiers 0–10, loaded
       only with VIP on; the other keys are read only then too, the max
       tier capped at 10).
     - Points are the account variable `VipPoints`; the tier, a transient
       `Vip` component, is the last one the points reach, capped at
       `MaxVipLevel`. A tier change renews `VipExpiration` 30 days out and
       gives the tier's bonus skill, level 1, held but never stored.
     - Enter-world runs the load listener, then the login one: the
       expiry check (an expired tier loses its depreciated points), the
       skill, `ExBRNewIconCashBtnWnd` (the gift mark while
       `Vip_Item_Bought` is unset) and `ReceiveVipInfo`. They run after the
       enter-world burst; Java's load runs at character select.
       `ExBrPremiumState` counts a tier above 0, read from the stored
       points.
     - Points come from the `VipUp` effect (the six VIP Gain Scrolls) and,
       with `LShopAffectPoints`, the limit shop and craft: the amount for
       each ingredient taken, currencies too.
     - `ExWorldChatCnt` shows 0 below tier 1, and `PcCafeOnlyVip` gates the
       non-retail PC café points.
     - The requests: `ExRequestVipInfo` (0xD0:0x110) and
       `RequestVipLuckGameInfo` (0xD0:0x10D, adena and L-coins cut to
       shorts).
     - The daily reset deletes every account's `Vip_Item_Bought` (new
       `DbCommand::DeleteAccountVarForAll`) and checks the online tiers'
       expiry.
     - `set_account_var_int` and `account_var_int` take any number type
       now.
     - Java quirks kept: listed at the top of the module (a tier change
       removes only the skill just below, so a drop keeps the old skill
       until relog; a drop renews the 30 days; with VIP off, a VIP Gain
       Scroll does nothing because Java throws first).
     - Not ported: the prime shop's VIP points (no prime shop) and the VIP
       attendance packets (E11.7, done).
5. Magic lamp (`MagicLampManager`, off in this dist's `MagicLamp.ini`).
   - Done (E11.5, 2026-11-04): `game_loop/character/magic_lamp.rs`.
     - `MagicLampConfig` and `MagicLampData` (`data/MagicLampData.xml`, 20
       lamps over five level ranges, loaded with the lamp on or off).
     - The charge is the player variable `MAGIC_LAMP_EXP`. A solo kill
       with the vitality rate charges it (beside the PC café points), and a
       party kill charges every member with exp: at least the level's
       share of the full lamp, through the level difference, the exp bonus
       and the charge rate.
     - A full lamp fires one lamp for the level (file order, each at its
       chance): its exp and sp, `ExMagicLampResult`, `ExMagicLampInfo`,
       then the lamp's visual skill (52038–52041) cast after the swing and
       the cast are broken. The remainder stays.
     - `EnterWorld` sends `ExMagicLampInfo` with the lamp on.
     - Effects: `MagicLampExpRate` (three new stats, shown in the info;
       the info goes after each stat recompute of a player holding one)
       and `ModifyMagicLampPoints`. The client's two lamp-game requests
       (0xD0:0x171/0x172) are read and ignored, as in Java.
     - Java quirks kept: listed at the top of the module (the rate effect
       never changes the charge, the level's share as the floor, one lamp
       however far past full, the old charge in the fired lamp's info).
     - Not kept: with no lamp for the level, Java loops for ever; here
       nothing fires.
6. Training camp (`TrainingCamp.ini`, off in this dist).
   - Done (E11.6, 2026-11-04): `game_loop/character/training_camp.rs`.
     - Essence keeps only the remains: nothing enters the camp (no script
       stores a `TrainingHolder` or sends `ExTrainingZone_Admission`).
     - `isInTraingCamp` reads the account variable `TRAINING_CAMP` (end
       time still ahead) and now joins the teleport window's and the
       shared location's special places and `CallPc`'s target check.
     - `NotifyTrainingRoomEnd` (0xD0:0xF5) ends a training under way: the
       end time, the skills, invul, visibility and movement freed,
       `ExTrainingZone_Leaving`.
     - The daily reset drops every account's `TRAINING_CAMP_DURATION`
       with the camp on.
     - `TrainingCampConfig` reads only `TrainingCampEnable`; the other keys
       feed the admission packet and the holder's timers, which nothing
       reaches.
     - Java quirks kept: a training under way is not "in the camp", and
       the account's row counts for every character on it.
     - Not kept: a malformed row reads as none (Java throws); the leaving
       request does not teleport, the port keeping no shared last location.
7. Attendance (`AttendanceRewards.ini`, off in this dist).
   - Done (E11.7, 2026-11-04): `game_loop/character/attendance.rs`.
     - `AttendanceRewardsConfig` (every key) and `AttendanceRewardData`
       (`data/AttendanceRewards.xml`, 28 days, loaded only with the
       attendance on, unknown items skipped).
     - The progress is `ATTENDANCE_INDEX`, `ATTENDANCE_DATE` and
       `ATTENDANCE_LOOP_RESET`. They are player variables, or account
       variables with `AttendanceRewardsShareAccount`.
     - Normal mode: one free day per 06:30. The reward request takes the
       day asked for and every skipped day before it. The check request
       only takes 100 L-Coin.
     - Real-days mode: a monthly cycle from `AttendanceCycleStartDay`. The
       first day not yet taken is free once a calendar day, after the
       login delay. Each missed day after it costs 100 L-Coin through the
       check request.
     - Enter-world: the delay, the popup list, `ExVipAttendanceItemList`,
       and the reward-ready notice `AttendanceRewardDelay` minutes later
       (a scheduled task tied to the login).
     - With the account shared, every character of the account in the
       world takes the progress and its list.
     - The daily reset clears `ATTENDANCE_DATE`, just before the VIP reset.
       `ExBRVersion` now carries `EnableAttendanceRewards`.
     - Client requests: 0xD0:0x108/0x27F (list), 0x109/0x280 (check),
       0x281 (reward).
     - Server packets: 0x34F–0x352 and 0x181.
     - Java quirks kept: listed at the top of the module. Examples: the
       06:30 reset goes back a day only under half past; the stored next
       06:30 keeps its seconds; the normal check gives nothing; any day can
       be asked for; the notice reads the progress from login.
     - Times are UTC, like the daily reset. Offline play is not ported; its
       dist value makes the account share unconditional.
8. Captcha (`Custom/Captcha.ini`, off in this dist).
   - Done (E11.8, 2026-11-04): `game_loop/character/captcha.rs`, with
     the image in `model/captcha.rs`.
     - `CaptchaConfig` (every key). The kill counts, last kill times and
       captchas made live on `World` (Java's static maps).
     - A monster kill by a player who isn't auto-playing counts. Past
       `KillCounter` plus a random extra, the player gets a six-digit
       captcha (`ReceiveBotCaptchaImage`, 0x18E) and `ValidationTime`
       minutes to answer.
     - `RequestCaptchaAnswer` (0xD0:0x111) and `RequestRefreshCaptcha`
       (0x112). Three wrong answers, or the timeout (a scheduled task
       tied to the request), cast Bot Report Status (55031, 1h movement
       block) through `bot_report::punish_bot_due_unsolved_captcha`, with
       `ReceiveBotCaptchaResult` (0x18F).
     - The image follows Java: 128×32 black, coloured digits at random
       heights, 20 dots and 6 lines in Java's random-draw order, and
       Java's DXT1 encoder (signed end-colour compare included).
     - Not kept: Java draws the digits with the host's AWT SansSerif bold
       font, which no two hosts need to agree on. Here they are a built-in
       5×7 face at double size.
     - Java quirks kept: listed at the top of the module. Examples: the
       requests work with the captcha off; a refresh or wrong answer keeps
       the time left; captcha ids are reused; a captcha is drawn and
       discarded when one is already under way.
9. Store and revenge history.
   - a. Done (E11.9a, 2026-11-04): the private store search,
     `game_loop/commerce/store_review.rs`.
     - Every private store sale (sell or package store as SELL, buy store as
       BUY) is kept in `item_transaction_history` and on `World`, loaded at
       boot, and cleared by the Wednesday weekly reset.
     - `ExRequestPrivateStoreSearchList` (0xD0:0x216): the open stores
       (cached `PrivateStoreReviewCacheTime` ms), filtered by store kind,
       name and Java's category tests, paged 120 per
       `ExPrivateStoreSearchItem` (0x2D6). Then the last
       `PrivateStoreReviewLimit` sales of each item found, per unit, in
       `ExPrivateStoreSearchHistory` (0x2D7) pages.
     - `ExRequestPrivateStoreSearchStatistics` (0x217): the five most sold
       items and five dearest sales (0x2D8).
     - Java quirks kept: listed at the top of the module. Examples: the
       stores and most-sold items come in Java's hash map orders; unknown
       categories find everything; history pages after the first hold 119.
   - b. Done (E11.9b, 2026-11-04): the revenge history,
     `game_loop/character/revenge.rs`.
     - A player's kill (a summon's counts for its owner) gives the victim a
       six-hour entry on the killer: 5 looks at the killer's location (the
       first free, then adena) and 5 teleports to them (L-Coins, Hide 922 on
       the way), behind Java's zone, death and combat checks.
     - For 100,000 adena the victim asks the clan or the ranking's top 50
       for help; each gets a shared entry with one teleport (100 L-Coins).
     - The five requests (0xD0:0x1E5–0x1E9) and the three packets
       (0x29E–0x2A0).
     - `character_revenge_history` is loaded at boot and rewritten at
       shutdown and by a new 30-minute `DailyResetManager.onSave` task,
       which also runs the world exchange's lazy store.
     - Java quirks kept: listed at the top of the module. Examples: entries
       are matched by name case-sensitively; a clan request also gives the
       victim a shared entry; a victim who asked for help loses their own
       teleports; expired entries go only at the next kill or save.
10. Events: (a) the mable game, (b) the unique gacha, (c) the Balok battle.
   - a. Done (E11.10a, 2026-11-04): the mable game,
     `game_loop/character/mable_game.rs`, with the board in
     `data/mable_game_data.rs` (`MableGameData.xml`, off in this dist).
     - The five requests (0xD0:0x1BC–0x1C0) and eight packets
       (0x26A–0x272), the button at enter-world.
     - Each colour of cell as Java has it: the growing buff (40205), the
       move, the boss dice duel, the prison, the item cells and the round
       reward; the reset into the next round for 10,000 adena.
     - The states are by account in `mable_game`, created on first use and
       written by the 30-minute `onSave`.
     - Java quirks kept: listed at the top of the module. Examples: nothing
       refills the "daily" rounds or the free dice; there is no save at
       shutdown; a free roll is spent even without a die; leaving prison
       moves one cell.
   - b. Done (E11.10b, 2026-11-04): the unique gacha,
     `game_loop/events/unique_gacha.rs` (`UniqueGachaManager` and the
     script's rewards file).
     - The five requests (0xD0:0x262–0x266) and seven packets
       (0x32C–0x332).
     - The manager starts on first use, as Java's singleton does. Starting
       restores the history, arms the 5-minute history store, and from then
       on sends the sidebar at login.
     - Rolls, the guaranteed reward, the temporary warehouse (`items` at
       `loc = 'GACHA'`, loaded at login while active, written at logout) and
       withdrawals into the inventory.
     - The script is a `LongTimeEvent` whose dates ended in 2023, so here it
       never reads its rewards and the gacha stays off. `unique_gacha::load`
       is there for E12's event framework to call in period.
     - Java quirks kept: listed at the top of the module. Examples: the
       restore reads the server's oldest 110 rolls; a roll on the top of its
       range costs the currency and sends nothing; a non-stackable withdrawal
       moves every instance.
   - c. Done (E11.10c, 2026-11-04): the Balok battle,
     `game_loop/npc/bosses/balok.rs` (the `ai/bosses/Balok` script and
     `BattleWithBalokManager`).
     - The four requests (0xD0:0x23C–0x23F) and five packets (0x2F8–0x2FC).
       The teleport to the battlefield costs 50,000 adena.
     - Every day at `BalokTime` (`GrandBoss.ini`, 20:30): 20 minutes of
       announcements, then the `BalokBattleground` mobs and a 30-minute
       battle. Points bring two waves of intermediate bosses, then Balok, or
       Lord Balok. The end gives the reward claim to players at 1,000 points,
       and 40 minutes later mails the top 30.
     - Java quirks kept: listed at the top of the module. Examples: nothing
       resets between days; the first online player under 1,000 points stops
       the reward loop, so the ranking mail is never sent; Lord Balok is not
       removed at the end.

### E12 — Quests and content (open-ended)
The gap at the start of E12, by Java class name against the port (2026-11-04):
147 quests (`Q10301`–`Q19911`), 14 `village_master` class transfers, the
`LongTimeEvent` framework and its 19 events, about 80 `ai` scripts (39
areas, 25 others, 15 bosses), 8 instances (with Dream Dungeon's 15 and Valakas
Temple's 5 scripts) and 7 custom scripts. The batches, in order:

1. The window quests. Done (E12.1, 2026-11-04): the 147 hunting and level
   quests, `Q10301_MoreExperience` through `Q19911_LevelUpTo90`, as a second
   table (`scripts/race_quests/hunting.rs`) on the race lines' `RaceQuest`.
   - The Java files fall into ten shapes. Four new pieces cover the ones the
     race lines lacked: no next offer; a quest-complete listener that offers
     the quest (Q10308–Q10321 and the other class copies); the level quests
     (Q19906–Q19911: the goal at the level, offered on a level change); and
     Q10304's third-class-group gate, which its login checks too. Q10510
     takes ACT only when its quest location is its start location.
   - `ON_PLAYER_QUEST_COMPLETE` is new: `QuestState.exitQuest(repeatable,
     playExitQuest)` fires it. That exit now plays its sound and fires the
     event for a quest that was not started, as Java's does.
2. The `village_master` class transfers. Done (E12.2, 2026-11-04): the 14
   scripts (`DarkElfChange1/2`, `DwarfBlacksmithChange1/2`,
   `DwarfWarehouseChange1/2`, `ElfHumanClericChange2`,
   `ElfHumanFighterChange1/2`, `ElfHumanWizardChange1/2`, `OrcChange1/2`,
   `FirstClassTransferTalk`) come back from before S8's removal, with their
   tests.
   - Essence's Java is Interlude's minus NPCs: the 32092–32098 masters and the
     313xx/319xx town masters are gone from the lists, and Halaster is 31587. The pages are
     unchanged. `DarkElfChange2` no longer gives a C-grade coupon, but the port
     already followed that.
   - Neither shadow coupon (8869, 8870) has an Essence template, so the
     masters' `giveItems` hands out nothing; the tests assert that absence.
     The proof items exist, but nothing in Essence hands them out.
3. The `LongTimeEvent` framework (dates, drops, spawns, the event NPC
   messages), then its events, the unique gacha's switch among them. In
   five parts:
   - a. Done (E12.3a, 2026-11-04): the framework and its managers, plus the
     three events current on this dist's dates.
     - Every `events/*/config.xml` loads at boot. A current event starts at
       once, a future one is scheduled, and a passed one only destroys its
       `destroyItemsOnEnd` items. Starting registers the drop list, spawns
       the NPCs until the end date, broadcasts the enter message and keeps
       it as a login announcement.
     - Event drops roll after a monster's own drops. `ItemDeletionInfo`
       carries the destroy dates. The shrine flag is kept but, as in Java,
       nothing reads it.
     - Dates are midnight UTC, as the port's other calendars.
     - The three current events: Legend of the Water Temple (Adela's page);
       Leona's Dungeon (`LeonasDungeonManager`, its ranking page, the Monday
       mail rewards and the login destroy of 97508/97509); and the Letter
       Collector (`LetterCollectorManager`, `ExLetterCollectorUI`,
       `ExLetterCollectorTakeReward`).
     - The unique gacha now reads its rewards when its event is current at
       boot. Its dates ended in 2023, so it stays inactive.
     - `TimelineManager` is not ported: it feeds a web server the port lacks.
   - b. Done (E12.3b, 2026-11-04): the four passed events that need no
     manager.
     - Continued Raid: Makhi's teleport, the trial-item buffs and the daily
       reset of `DAILY_CONTINUED_RAID_GET_REWARD`.
     - Defeat the Queen: Antri's teleport, and Jio's prophecy buff and exit
       inside the Queen Ant instance.
     - Battle with Keber: Bonnie's teleports and the hourly battle. Minions
       fill three fields, past 200 kills a field respawns elites, then the
       bosses come for five minutes.
     - Holiday out of Schedule: the trees' buff every 7 s, Santa's visits at
       11:00 and 21:00, and the daily account gift.
     - Keber and Holiday register only when current at boot, as in Java.
       Their dates have passed, so both stay inert.
     - `onSpawn` now fires after the NPC is fully indexed, so a hook may
       delete what it spawned (Java's listener runs after the spawn).
   - c. Done (E12.3c, 2026-11-04): four NPC events and the lucky game.
     - Blossom Festival: Augustina's reward, once per 24 hours from level 60.
     - Chef Monkey: his page; its links are multisells.
     - Fortune Hunters: Verlin's Messenger's buff, once per 24 hours.
     - Eve the Fortune Teller opens the lucky game. The game is ported whole:
       `LuckyGameData.xml`, `RequestLuckyGamePlay`, `ExStartLuckyGame` and
       `ExBettingLuckyGameResult`.
   - d. Done (E12.3d, 2026-11-04): the squash events, Squash Event, Merry
     Squashmas and Watermelon Ninja (`scripts/squash_events.rs`).
     - The plants grow on nectar, take damage only from the weapons their
       script allows, and drop from their own tables.
     - `CoreAiDisabled` is a new marker: a monster carrying it keeps its
       attack intention but never runs its own attack think (Java
       `disableCoreAI`).
     - NPC damage is now blocked by the admin invul flag, as Java's
       `isHpBlocked` checks `isInvul`.
     - `death::drop_item_to` is split out of the event drop, so a script
       can drop an item at a monster for its killer.
   - e. The passed events with their own managers or packets, in four
     parts:
     - e1. Done (E12.3e1, 2026-11-04): Golden Wheel and Balthus Festival.
       - Golden Wheel is `PaybackManager` (`events/golden_wheel.rs`): coins
         spent in the event multisell count toward a reward ladder.
         Multisell purchases now notify it (`ON_MULTISELL_BUY_ITEM`).
         `ExPaybackList`/`ExPaybackGiveReward` and the three payback
         packets are ported.
       - Balthus Festival is `BalthusEventManager` (`events/balthus.rs`):
         the hourly lottery cycle, its window (`ExBalthusEvent`) and
         `RequestEventBalthusToken`. Java never adds a participant, so
         nobody wins and the mail branch is not ported. Sibi's supply box
         is in `scripts/long_time_events.rs`.
       - `npc_html_message_sized` carries a window size.
     - e2. Done (E12.3e2, 2026-11-04): Black Coupon
       (`events/black_coupon.rs`).
       - An enchant failure that destroys the item records it whatever the
         dates. The 30-minute save and shutdown write it to `black_coupon`.
       - In period, a coupon buys a record back at its old level, through
         `RequestItemRestoreList`/`RequestItemRestore`. Records load at
         login and flush at logout.
       - The coupon's item handler opens the window (`ExItemRestoreOpen`).
       - Multi-enchant is not ported, so its record call is not either.
     - e3. Done (E12.3e3, 2026-11-04): Cross Event (`events/cross_event.rs`).
       - The 4x4 coupon board: cells, line rewards, the rare reward, resets
         and the daily reset of the reset count. All five
         `RequestCrossEvent*` packets and their replies are ported.
       - The board is restored at login and kept in the player's variables
         whatever the dates, as Java does.
       - Java's rare-reward request pays without checking a reward is owed,
         and a reset goes through without the adena. Both are kept and
         documented; both only pay in period.
     - e4. Done (E12.3e4, 2026-11-04): Secret Shop (`events/secret_shop.rs`).
       - The daily noon-to-one ticket draw (UTC): three shuffled top rewards
         plus the day's rest, the 100 ms ticket queue, the window and its
         5 s refresh, the server announce and the clan mates' reward mail on
         a top win. Both `ExRequestFestivalBm*` packets and the four
         replies are ported.
       - The manager starts and stops with the long-time event, as the
         script's `startEvent`/`stopEvent` overrides do.
       - Java's opening schedules a close nothing can cancel, so an early
         close (all top rewards won) leaves a second opening running every
         day after. Kept and documented with the other quirks.
4. The `ai` scripts: areas, others, bosses. The gap by Java class name
   (2026-11-04): 38 areas, 25 others, 14 bosses. In parts:
   - a1. Done (E12.4a1, 2026-11-04): twelve small area scripts.
     - The kill ambushes (`scripts/area_ambushes.rs`): `Cemetery`,
       `FieldOfMassacre`, `PlainsOfGlory`, `SilentValley`, `WarTornPlains`,
       `WastelandOasis` and `SelMahumThief`.
     - The Primeval Isle buffs (`scripts/primeval_buffs.rs`): `SayhaBuff`
       and `BurningBuff`.
     - The Lair of Antharas (`scripts/antharas_lair.rs`): `Tarr`, whose bridge
       teleport shows only in a peace zone, and `Karim`, who appears daily
       from 18:50 to 19:20 (UTC).
     - `Tarba` (`scripts/tarba.rs`): a free Orc Barracks teleport once a day.
   - a2. Done (E12.4a2, 2026-11-04): Bee Hive and Dragon Valley, and the
     boot pass's template switch.
     - The boot pass now skips a `<spawn spawnByDefault="false">` template
       whole, as `SpawnData.init` does; only the group flag was read before,
       so all 29 such templates stood at boot. Their owners are `ai` scripts
       still to port (Seven Signs dungeons, Chaotic Bosses, Lands of Shadow,
       Fairy Invaded Lands, Frost Lord Castle, Aztacan), Balok, Keber and the
       Orc Fortress siege; until a script lands its areas stay empty, as in
       Java without it.
     - `BeeHive` (`scripts/bee_hive.rs`): the Tag and Rusty calls, the pet
       buffs and the Tag rewards.
     - `DragonValleySaturdaySpawn` and `Fellow` (`scripts/dragon_valley.rs`).
       Java switches the valley once, at boot: its re-run returns while the
       scheduling flag is still set. Kept and documented. Fellow has no
       spawn on this dist.
   - a3. Done (E12.4a3, 2026-11-04): the rest of the small area NPCs.
     - `Ateld` joins `Fellow` in `scripts/balthus_knights.rs`: the same
       channel teleport, to Baium's floor. Neither has a spawn on this dist.
     - `Kerr` (`scripts/kerr.rs`): three Kerrs on fourteen spots, a minute's
       respawn.
     - `EvasAvatar` (`scripts/evas_avatar.rs`), with `QuestCtx::trigger_cast`.
     - `HellboundMessenger` and `CitadelTeleport`
       (`scripts/hellbound_npcs.rs`).
     - `EilhalderVonHellmann` was already ported (`game_loop/npc/area.rs`).
     - `Beoro` moves to the `others` part with `Atingo`, whose pets it
       spawns.
     - `PaganKeys` (Salvation's, not in Essence's Java) still dropped Pagan
       Temple keys from 22140, which is Kerr in Essence. Removed in c4.
   - b1. Done (E12.4b1, 2026-11-04): zone switches.
     - Zones get Java's base membership gate (`ZoneGate`): any `<stat>`
       turns it on, and then a disabled zone or a player outside
       `affectedLvlMin/Max` is not a member. The level miss shows the
       "your level does not meet the requirements" banner on every
       revalidate, as in Java. Scripts flip zones at runtime through
       `World::zone_enabled` (`set_zone_enabled_by_name`).
     - This also turns off the four water zones the dist ships with
       `default_enabled=false` (three Water Temple zones and the Giran
       square), which were live before.
     - `TeleportZone` is a new kind; `teleportzones.xml` loads its seven
       zones, and entering one sends the player to its oust point.
     - `GiranZoneEffect` (`scripts/giran_zone_effect.rs`) and
       `IvoryTowerTeleportZones` (`scripts/ivory_tower_teleport_zones.rs`),
       which keeps Java's 12-hour `Calendar.HOUR` quirk in UTC.
     - Not kept yet: the gate's instance check and race/class filters.
       The Water Temple instance turns its three water zones on per
       instance (`setEnabled(state, instanceId)`); that and the instance
       check land with the instance.
   - b2. Done (E12.4b2, 2026-11-04): Hellbound raids and the fairies.
     - `Satina` and `Ryuminir` (`scripts/hellbound_raids.rs`): Saturday at
       14:00 / 12:00, an hour each. `hellbound.xml` now loads (the island
       script zone, the Ivory Tower no-landing and camp no-restart zones).
       Java quirks kept: killing any NPC of the boss id (both have ordinary
       spawns too) cancels the scripted one's hour and moves the start to
       next week; the island zone that hears Satina's banner doesn't reach
       her spots.
     - `FairyInvadedLands` (`scripts/fairy_invaded_lands.rs`), state on
       `World::fairy_invaded_lands`. Java quirks kept: the guardians' own
       kills count, and the one-second despawn on their death is dropped
       because the hour-long timer of the same name is pending.
     - `spawn_template_named` / `despawn_template_named` move into
       `npc/spawn_scripts.rs` (Dragon Valley had the first).
     - The Eva's Avatar test forces every roll in its blessing step: the
       casts can roll before the leaf does, and it failed under load.
   - b3. Done (E12.4b3, 2026-11-04): Tower of Insolence, Frost Lord days.
     - `EnergyOfInsolence` (`scripts/energy_of_insolence.rs`). Only 21981
       of its monsters is spawned on this dist, and in Essence that id is
       Gray Keltir (level 1, 85 spawns): it drops Unidentified Rock at 5%
       for killers up to level 10. Elmoreden and Amon have no spawns, and
       Elmoreden's `Privates` is empty, so a GM-spawned one stays
       invulnerable. Not kept: Java's one static task per guardian id.
     - `FrostLordAvailability` (`scripts/frost_lord_availability.rs`) sets
       `AvailableFrostLord`, which the timed hunting zone list reads. Java
       quirk kept: a moment already past at boot slips one day, not seven,
       for as long as the server runs.
   - b4. Done (E12.4b4, 2026-11-04): Frost Lord's Castle.
     - `FrostLordCastleZone` (`scripts/frost_lord_castle_zone.rs`): the
       Tuesday/Thursday raids, Glakias, the Charged Crystal and the
       Undercover Agent's paid passages.
     - New script hook `despawn_npcs` / `on_npc_despawn` (Java
       `addDespawnId` / `onNpcDespawn`), fired from `npc::despawn_npc`.
     - `no_bookmark.xml` now loads (1090 `ConditionZone`s; `frost_castle_zone`
       is one of them, and the revenge teleports read `NoBookmark`).
     - `QuestCtx::last_folk_npc_in_range`.
     - Java fires the passage events twice (its global bypass listener, then
       the `Script` link); both are kept, so a refused passage says so twice.
       The port has no `validateHtmlAction`, so both routes check that the
       in-range folk NPC's page offers the button, and the raid spawns are
       timer-only. Without that, any client could reach the free Glakias
       teleport or spawn the raid bosses by bypass.
     - Java quirks kept: Reggiesys/Slicing spawn at x=14859, far from the
       castle; the two western entrances are one point; the Ancient Ruins
       Undercover Agent offers the castle passages too.
   - b5. Done (E12.4b5, 2026-11-04): the Dwelling of Spirits residences.
     - `ResidenceOfKingIgnis`, `ResidenceOfQueenNebula`,
       `ResidenceOfKingProcella`, `ResidenceOfKingPetram`
       (`scripts/residence_of_*.rs`). The four bosses spawn only in the
       Dwelling of Spirits instance (template 214), which is part of the
       instances milestone. Until then the tests spawn them into a bare
       instance of that template.
     - Instance NPCs now carry their instance before `onSpawn` runs
       (`npc::spawn_npc_at_in`), as in Java. Before this, an `onSpawn` that
       read the NPC's instance saw none.
     - NPC invisibility: a hidden NPC's `NpcInfo` goes only to GMs, and
       un-hiding it re-broadcasts it. New `QuestCtx::is_invisible` /
       `set_invisible` / `set_abnormal_visual`. `EnergyOfInsolence` now uses
       the last one.
     - Java quirks kept:
       - Ignis's Fire Rage levels 7-9 are unreachable (the bands compare
         against 0.7/0.5/0.3, not 0.07/0.05/0.03).
       - Procella's Storms only cast Hurricane Bolt on a player who has
         learned it, so they never do.
       - Procella's and Nebula's kills cancel nothing; their timers end
         only when the body decays.
       - Petram's shouts are plain text.
     - `34414.htm` (Siben) belongs to `AztacanArea`, so it is left for that
       batch.
   - b6. Done (E12.4b6, 2026-11-04): `GardenOfAuthority`
     (`scripts/garden_of_authority.rs`).
     - Radin comes daily at 23:00 UTC for an hour. While she is out, the
       five cube zones teleport players to the exit point. Her killer gets
       an A-grade enchant scroll, and then Phon appears for five minutes.
     - Zones whose XML gives no id now get Java-style dynamic ids (300001
       and up, in this loader's order). New `QuestScript::enter_zone_names`
       lets a script listen on such a zone by name. New
       `space::zones::players_in_zone_named`, which `FrostLordCastleZone`
       now uses too.
     - Phon's teleports need the bypass's NPC to be Phon. This stands in
       for the missing `validateHtmlAction`.
     - Java quirks kept:
       - Phon spawns at y=883279, off the map, so the teleports are
         unreachable.
       - The `fg_authority_thz` arrival branch never runs: no listener is
         registered on that zone. If it ran, every player walking in would
         spawn another Radin.
       - The hour is not cancelled by the kill.
   - b7. Done (E12.4b7, 2026-11-05): `LandsOfShadow`
     (`scripts/lands_of_shadow.rs`).
     - Each of the five Sapling spots counts kills by High Elf players
       while its light is off. The 50th kill brings the Mother Tree and
       Mother Tree's Light (48914) for 30 minutes.
     - Fix: the effect, damage and swamp sweeps read the runtime zone switch
       (`zones::zone_enabled`) instead of the load-time `default_enabled`.
       Before this, a zone a script switched on never applied anything.
       The two disabled-zone test fixtures now set the switch the way the
       loader does.
     - As in Java, a player already standing in the zone when it switches
       on is only counted in after their next zone revalidation.
     - Java quirk kept: the kill count resets only when the Mother Tree
       leaves.
   - b8. Done (E12.4b8, 2026-11-05): `SevenSignsDungeons`
     (`scripts/seven_signs_dungeons.rs`).
     - The six Ziggurats spawn at load. Every day at 21:55 UTC every
       online player gets the Catacombs HUD button and the two screen
       messages.
     - At 22:00 the three catacomb spawns come out for two hours, the
       entrance Ziggurats let players in, and every player who can
       teleport gets a 60-second offer to go to the Catacomb of the Witch.
       Players logging in during those hours get the button and the offer.
     - New: `ex_popup_event_hud` (`PopupEventHud`, 0xFE 0x392); `DlgAnswer`
       routes the offer's `S1_3` before the admin confirmation, and leaves
       it to the admin confirmation while one is pending, as Java does.
     - Shared from `teleport_list`: `go` (the teleport via the Teleport
       skill's cast) and `scripted_teleport_refused`.
     - Not kept: the `TimelineManager` registration (no timeline page in
       the port).
   - b9. Done (E12.4b9, 2026-11-05): `AztacanArea`
     (`scripts/aztacan_area.rs`). The areas are complete.
     - At 00:00, 06:00, 12:00 and 18:00 UTC `Before_Mobs` goes and
       Aztacan comes for an hour, locked (invulnerable, rooted,
       unselectable) with four locked Defensive Totems and the four gate
       keepers (`boss_guardianmobs`, no respawn).
     - A keeper's death unlocks the totem wearing its name; the fourth
       totem down unlocks Aztacan. His death or the hour's end clears the
       ritual, and `Before_Mobs` returns 20 seconds later. Players in zone
       2922800 see the countdown (`ExSendUIEvent`).
     - Siben: three gates for 100 000 adena each and buy list 3441401.
     - Quirks kept: the totem count carries over to the next ritual when
       one times out; Siben is a Folk, so only a GM can buy from her list.
     - Not kept: the summon-spawn animation; NpcInfo's targetable bit is
       still the template's.
     - `spawn_scripts::template_groups_named` is now `pub(crate)`.
   - Others, by Java class (2026-11-05): the subjugation purges were
     already in `character/subjugation.rs`. All ported as of c7.
   - c1. Done (E12.4c1, 2026-11-05): small `others`
     (`scripts/others_small.rs`, `scripts/phantom_mask_effect.rs`).
     - `SeeThroughSilentMove`: seven monsters notice silent-moving players
       (`SeesThroughSilentMove`, read by the aggro gate next to the raid
       exemption).
     - `TrainingDummy`: the three dummies get `CoreAiDisabled` and
       `Immobilized`.
     - `DivineBeast`, through a new `addSummonSpawnId` hook
       (`summon_spawn_npcs` / `on_summon_spawn`, fired for servitors and
       pets). Transformation 258 does not exist, so the beast is sent back
       at the first check.
     - `FirstLoginBuffs`: `EnableFirstLoginBuffs` (Player.ini, on) stores
       `FIRST_LOGIN_BUFF` at creation (`NewCharacter.variables`); the first
       login applies the five buffs, or the four samurai stances to an
       Ashigaru.
     - `PhantomMaskEffect`: called from `notify_attack`/`notify_kill`, its
       filter tested on the template. Quirk kept: the spawn chance is 1000
       out of 1000, so every marked kill calls a Ghost Knight.
     - Not ported, never firing on this dist: `Incarnation` and
       `Servitors/TreeOfLife` (no templates for their NPCs).
   - c2. Done (E12.4c2, 2026-11-05): `Atingo` (`scripts/atingo.rs`) and
     the Bee Hive's `Beoro` (`scripts/beoro.rs`), which a3 had moved here.
     - Atingo spawns ten minutes after load and after each death, at one of
       four spots, and calls one invulnerable pet per life, freed by his
       death. Java's HP-change listener is read on each hit here, so the
       pet comes one hit earlier and not on regeneration.
     - Beoro, as Java writes him, cannot be hurt: `onAttack` gets the
       player, and `Player.isPet()` is false, so every hit (a pet's too) is
       healed back and petrifies the owner (Beoro's Roar 48469). The
       Hermit Beoro and Royda branches are ported but unreachable from
       Beoro; a Royda that exists calls its pet under 70%.
     - New transient `World` fields for script callbacks:
       `quest_attack_damage` (`onAttack`'s damage) and
       `quest_skill_see_targets` (`onSkillSee`'s targets).
   - c3. Done (E12.4c3, 2026-11-05): `TalkingGuards` and `SiegeGuards`
     (`scripts/guards.rs`).
     - TalkingGuards: about 120 town guards whisper one of three lines and
       open no window. The six guards Java lists twice whisper twice.
     - SiegeGuards: guards stop random walking, and those whose template
       attack (`NpcTemplate.base_attack_type`, new) is neither SWORD nor
       POLE are rooted. A defender not registered on the guard's field
       drops out of its hate when they hit it.
     - Not kept: the 3-second `AggroCheckTask`. `Npc.getFort()` has no
       distance bound, so with Orc Fortress loaded every guard's field is
       122, and the task would make castle guards attack their own
       defenders. The engine's guard scan keeps the castle as the field.
   - c4. Done (E12.4c4, 2026-11-05): off-chronicle scripts dropped. The
     user wants 100% coverage of the Essence Java and nothing from other
     chronicles (2026-11-05), so every registered script was checked by
     class name against the Essence `dist/game/data/scripts` tree.
     - Removed, with their tests and state: `ElrokiTeleporters`,
       `FeedableBeasts` (with the tamed beast: no Essence script spawns a
       `TamedBeast`), `ForgeOfTheGods`, Den of Evil's `RagnaOrcLeaders` and
       `FrightenedRagnaOrc`, `FrozenLabyrinth`, `HotSprings`, `PaganKeys`,
       `PaganTeleporters`, `PrimevalIsle` (`SayhaBuff`/`BurningBuff` stay),
       `Tunatun`, `ToIVortex` and the three Mammons. `AnnounceMammonSpawn`
       stays, as Java's `NpcConfig` keeps it with no reader.
     - The multisell tests move from the Mammon lists to Essence's: the
       Fishing Guildsman's 3001202 for the `<npcs>` gate, Pinter's armor
       unsealing 3084602 for `exc_multisell` and `maintainEnchantment`.
     - Left for the bosses part: `AntharasHeart` (Heart of Warding 13001)
       and the Antharas fight it enters. Essence's `Antharas.java` is a
       different script (Herphah 34241, eggs, a weekly Sunday 20:00
       respawn), so the boss is rewritten there and the heart goes with
       the old fight. The other boss modules get the same check.
     - Strict parity also reopens two earlier choices: c3's
       `AggroCheckTask` gets ported as written, and `CastleSideEffect`
       (skipped in Interlude for `ExCastleState`) is an Essence script.
   - c5. Done (E12.4c5, 2026-11-05): `Deton`, `ClanStrongholdDevice`,
     `ProvisionalHalls`, `CastleSideEffect`, and `SiegeGuards`' aggro task.
     - `Deton` (`scripts/deton.rs`): free teleports into Field of Massacre,
       Plains of Glory and War-Torn Plains, the page picked by his post.
       Elsewhere he opens nothing, as Java's null first talk does.
     - `ClanStrongholdDevice` (`scripts/clan_stronghold_device.rs`): the
       seven Cruma devices. A clan member captures one; the clan's kills of
       the Cruma monsters then give the Clan Stronghold Effect (48078) to the
       killer, and clan mates near the device cast it. New
       `NotAutoAttackable` (Java `setAutoAttackable(false)`) on the
       `is_auto_attackable` player path, and `NpcInfo`'s clan block now
       shows on the device and on Doppelgangers anywhere.
     - `ProvisionalHalls` (`scripts/provisional_halls.rs`): Kerry sells the
       nine Talking Island halls (186–194) on weekends for 50M adena, held
       two weeks in global variables. Kerry and the Maid have no spawns on
       this dist.
     - `CastleSideEffect` (`scripts/castle_side_effect.rs`): entering a
       castle town zone sends `ExCastleState` (new packet, 0xFE 0x130) for
       every castle.
     - `SiegeGuards`: the 3-second `AggroCheckTask` and the residence guard
       lists, as written, with the siege-end clean-up called from
       `siege::end_siege`. With Orc Fortress loaded every guard sits on
       list 0 with field 122, so castle defenders are targets: Java's
       behaviour, documented in `scripts/guards.rs`.
   - c6. Done (E12.4c6, 2026-11-05): `Proclaimer` and
     `AdditionalServicesAdvisor`.
     - `Proclaimer` (`scripts/proclaimer.rs`): the nine castle proclaimers
       whisper, show the nearest castle owner's gift page and cast Blessing
       of Light (19036); the dark side gets the refusal page. No spawns on
       this dist.
     - `AdditionalServicesAdvisor` (`scripts/additional_services_advisor.rs`):
       Juni checks the Class Change Coupon conditions and creates instance
       190; Hermin there does the race, class and gender pages and the
       rebuild (books refunded, skills and effects gone, SP scrolls and the
       race mount book, appearance reset, olympiad record deleted, then
       disconnect). Juni has no spawn on this dist. The Java quirks kept are
       listed in the module doc.
     - New `DbCommand::RemoveNobleStats` (`Olympiad.removeNobleStats`),
       `instances::exit_to` (`teleToLocation(loc, null)` from inside an
       instance), and `ex_subjob_info` now takes the `SubclassInfoType`.
   - c7. Done (E12.4c7, 2026-11-05): `GameAssistant`
     (`scripts/game_assistant.rs`), the Dimensional Merchant. Its pages
     open in the premium window (new `ExPremiumManagerShowHtml`, 0xFE
     0x21C); the buttons send the freight windows, the augment-cancel and
     soul crystal windows, 31 multisells, the Adventurer's Marks and the
     Sayha cloak exchanges. Like Java, it hears every `Script GameAssistant`
     bypass through the player-bypass listener, so a button pressed beside
     the clicked merchant runs twice. The other quirks are in the module doc.
   - d1. Done (E12.4d1, 2026-11-05): the bosses part opens with Antharas.
     - The old lair fight is gone: `npc/bosses/antharas.rs` (cinematic,
       waves, the Heart of Warding entry), `scripts/antharas_heart.rs`, their
       scheduler tasks, the damage hook and the tests.
     - New `scripts/antharas.rs` (`Antharas`, `AntharasEntrance`), as
       written: the stage boss (29151–29153) spawns every Sunday 20:00 at
       the arena for an hour, invulnerable behind eight immobile eggs; each
       egg killed calls the stage's Tarask Dragon onto its killer. On the
       kill the stage rises and Herphah appears at the body for 20 minutes
       with item 96350 (1/5/10 by stage, 200 claims) for the killer's
       channel or party. The static Herphah teleports level 85+ players into
       the arena while he is up. Entering `giran_2321_001` lights emitter
       23210002. The quirks kept (the fight runs any day before 21:00 on a
       boot, zone 70050 is the old lair so minion clean-up and the death
       sound reach nobody, the script-wide threat table) are in the module
       doc.
     - Grand-boss plumbing Java has and the port lacked:
       `GrandBossManager.addBoss`/`storeMe` (each live boss's location and
       HP saved every 5 minutes and at shutdown), an
       `on_grand_bosses_loaded` script hook (the boss row arrives after
       `on_load`), and `NoReturnToSpawn`
       (`Attackable.setCanReturnToSpawnPoint(false)`), which stops the idle
       walk home and the random walk.
   - d2. Done (E12.4d2, 2026-11-05): the simple grand bosses run on their
     Essence scripts, and the old generic lifecycle now covers Baium only.
     - Gone: `npc/bosses/{core_boss,orfen,queen_ant}.rs`, their scheduler
       tasks, the damage and kill hooks, the faction-call test hook and
       their tests.
     - New `scripts/core_boss.rs`: 19 script minions that come back a
       minute after dying, at the spot where they fell. On Core's death,
       two exit cubes for 15 minutes and the minions cleared 20 s later.
     - New `scripts/orfen.rs`: an attacker 300–1000 away, or a nearby
       buffer, can be taunted, dragged onto her and paralysed. There is a
       10000 leash back to her fixed point, and no half-HP relocation.
     - New `scripts/queen_ant.rs`: she spawns at the Essence nest with the
       larva and her Privates. Nurses heal the larva, else the queen.
       Over-levelled players who come into range are cursed. Royal guards
       return after 280–320 s and nurses after 10 s.
     - New `scripts/zaken.rs`: always at his fixed point, on the new
       168 h ± 48 h window.
     - All four roll the respawn spread in milliseconds.
     - The quirks kept are in the module docs: the Interlude nest
       coordinates in Queen Ant, and the 17 template Privates Core brings
       on top of his 19 script minions.
     - Plumbing:
       - a script `addSpawn` of a master monster spawns its Privates;
       - `startQuestTimer` no-ops while a timer of the same name is
         pending, and `cancelQuestTimers(name)`;
       - `RaidMinion`, plus a custom minion respawn delay;
       - `//respawnall` re-runs the boss scripts' boot hooks.
   - d3. Done (E12.4d3, 2026-11-05): Baium is a script, and the generic
     grand-boss lifecycle is gone.
     - New `scripts/baium.rs`, ported from the Essence `Baium.java`, which
       is also where its quirks are listed. The old `npc/bosses/baium.rs`
       scheduler chain is replaced. Its event names (`wakeUp`, `enter`,
       `teleportOut`) no longer matched the Essence pages (`WAKE_UP`,
       `ENTER`, `EXIT`), so the statue, the vortex and the cube had no
       working buttons.
     - The scene runs as script timers. The waker is pulled to Baium's feet
       16 s in and struck with Baium's Gift; 27 s in the archangels arrive
       and he takes his AI back.
     - The three-slot threat table and the skill ladder are Java's.
       `onCreatureSee` feeds the table (clerics weigh more as he weakens),
       and `onSpellFinished` re-runs the skill choice a second later.
     - Inactivity: 30 minutes without a hit puts the statue back; after 5
       minutes without a hit, below 75% HP, he heals himself.
     - A kill counts only from the rooftop. It opens the exit cube for 15
       minutes, then the rooftop is cleared.
     - GM events: `RESPAWN_BAIUM`, `ABORT_FIGHT` and `DESPAWN_MINIONS`.
     - New `BaiumRecognizeHero` config.
     - Removed:
       - `on_grand_boss_killed`, `resolve_at_boot`, `GrandBossRespawn`,
         `GrandBossConfig::window_for`;
       - the Baium scheduler tasks, the damage and kill hooks, and the
         unused threat and combat-clock helpers.
   - d4. Done (E12.4d4, 2026-11-05): Frintezza is two scripts on the
     Essence instance (205).
     - New `scripts/last_imperial_tomb.rs`, ported from the Essence
       `LastImperialTomb.java`, quirks in its module docs. It replaces the
       Interlude `npc/bosses/frintezza.rs`, which ran template 136 with the
       old guide and cube ids.
       - The crawl: the alarm, the first room, the choir, the second room,
         then the route opens and the intro starts a minute later.
       - The intro, the second morph and the finish run as script timers
         with Java's 11-argument cameras.
       - The fight: a song every 90 s and a demon per standing portrait
         every 20 s (up to 24). Dewdrop kills a portrait. The first morph
         is at 80%, the final form at 20%. The final form's death finishes
         the instance and plays Frintezza's death.
       - A member who returns after the route opened lands in
         Frintezza's room.
     - New `scripts/scarlet_van_halisha.rs`: Scarlet's skill tables and
       targeting. The script-wide state is on `World`.
     - Plumbing:
       - NPC hand overrides (`setRHandId` / `setLHandId`) in `NpcInfo`;
       - `QuestCtx::clear_player_target`;
       - `space::visibility` is now crate-visible.
     - Removed: the Frintezza and Scarlet scheduler tasks and their tests.
       The instance-template test now reads 205.
   - d5. Done (E12.4d5, 2026-11-05): `ChaoticBosses` and `LimitBarrier`.
     - New `scripts/chaotic_bosses.rs`, from the Essence `ChaoticBosses.java`;
       quirks in its module docs.
       - At 20:00 every day, any standing chaotic boss is removed and one of
         the four (29170–29173) spawns at the Seal of Shillien.
       - Its spawn swaps in its own `Seal of Shillien … Monsters` set.
       - The seal's client look (`ExChangeClientEffectInfo(0, 0, 2..5)`)
         goes to players who enter the seal or its teleport circle.
       - At boot, a random boss's monsters are up and no boss stands.
       - A killed boss comes back after Java's overflowed delay,
         500,654,080 ms (about 5 d 19 h).
     - `LimitBarrier` is `@Disabled` in the Java, which never loads it, so
       there is nothing to port.
     - `TimeUtil.getNextTime` is now `game_loop::time::delay_to_next`,
       shared with `Karim`.
   - d6. Done (E12.4d6, 2026-11-05): the Tower of Insolence bosses and
     Vulcan; quirks in each module's docs.
     - New `scripts/tower_of_insolence_bosses.rs`:
       - `Anais`, `Galaxia`, `Juriel` and `Phiriel` are one `WeeklyBoss`
         with four constructors. Each comes at 22:30 on its weekday
         (Monday to Thursday) on the rooftop and leaves a minute before the
         next one.
       - `RamdalGroup`: Ramdal comes at 16:30 and 21:30, and each kill
         brings the next of the twelve climb bosses one floor up.
       - Java quirk kept: only a kill starts the next wait, so an unkilled
         boss is gone until a restart.
     - New `scripts/vulcan.rs`:
       - `FireSpirit`: the paid furnace passages, the lair in and out, and
         Vulcan (1 in 10 enraged) on Valation's death. A spirit is left at
         each Valation or Vulcan body.
       - `Vulcan`: the soul waves on the first hit and at half HP, and the
         lava, ranged and fire attacks.
       - `VulcanLair`: the lair's emitter.
       - Java quirks kept: the soul flags never reset. Surveillance and the
         lava have no effects in the datapack.
     - `npc::cast::check_use_conditions` is now crate-visible (its test
       hook is gone). New `sm_ids::NOT_ENOUGH_ADENA_2` (4157).
   - d7. Done (E12.4d7, 2026-11-05): `Kuka`, `SevenSignsRBs` and Glakias.
     With this, every `ai/bosses` script is ported. Quirks are in each
     module's docs.
     - New `scripts/kuka.rs`:
       - Kuka comes at :50 of even hours and returns on that pattern after a
         kill.
       - Khamin's pathway is open from :30 to :50 of even hours, while Kuka
         stands, or with Proof of Courage.
       - The camp sends everyone else out.
       - Kuka's death gives the killer the proof and brings Jisra onto
         them.
       - Java quirk kept: the despawn tasks repeat every two hours from the
         first hourly match after boot, so their phase depends on the boot
         time.
     - New `scripts/seven_signs_rbs.rs`:
       - The Gatekeeper Spirits take a party, command channel, GM or lone
         player into Anakim's or Lilith's sanctum while the boss is up, with
         the 300-player cap and the 1000 range.
       - A death leaves the exit spirit and shields the other boss for five
         minutes.
       - The events are checked against the spirit whose page offers them.
     - New `scripts/glakias.rs`: `GlakiasEasy` and `GlakiasHard` are one
       `Glakias`. Java quirk kept: the HP fraction is compared with 45, so
       the low-HP table runs from the first hit.
5. The instances.
   - e1. Done (E12.4e1, 2026-11-05): `GolbergRoom`, `QueenAntLair` and
     `LeonasDungeon`. Quirks are in each module's docs.
     - New `scripts/golberg_room.rs`:
       - Sora takes the key, then the room runs its entry conditions.
       - Golberg walks out talking.
       - His death finishes the room and drops a chest a second, by party
         size.
     - New `scripts/queen_ant_lair.rs`:
       - Jio's party, command channel or GM entry.
       - Rain of Stones and one minion wave per 10% band.
       - The nurses' heal beat.
       - The Queen's death brings Jio and finishes the lair.
     - New `scripts/leonas_dungeon.rs`:
       - Entry, Leona's weapon, transformation and blessings.
       - The difficulty waves with their one-minute lock.
       - The 30-minute run with its window and event trigger.
       - The cleanup on leaving.
     - The ranking now gets points: `add_points_for_player` gives 60 a
       minute to everyone in a running dungeon. Each add saves the whole
       table through the new `DbCommand::SaveLeonasRanking`.
   - e2. Done (E12.4e2, 2026-11-05): `MonsterArena` and `WaterTemple`.
     Quirks are in each module's docs.
     - New `scripts/monster_arena.rs`:
       - Koldrut Jay's clan entry, and the way back in for members of the
         same command channel.
       - The clan's boss each minute by its stored progress.
       - The supply boxes.
       - Clan Exuberance: given unstored at login, taken away when a member
         leaves the clan (hooked into `remove_clan_member`).
     - New `scripts/water_temple.rs`:
       - Aos's opening.
       - The 5% floods floor by floor.
       - Elle or Aber, with rewards for whoever hit them.
       - The Erosion Priests.
     - Zones now do Java's instance check. A zone tagged with `instanceId`
       counts only inside that template's instances, and nothing else counts
       inside an instance. Zones can also be switched per instance
       (`set_zone_enabled_in_instance_by_name`).
     - `add_unstored_skill` and `remove_unstored_or_known_skill` moved from
       the ranking module to `game_loop::skills` so both callers share them.
       `MONSTER_ARENA_VARIABLE` moved to `global_vars`.
   - e3. Done (E12.4e3, 2026-11-05): `ContinuedRaidBattle`. Quirks are in
     the module's docs.
     - New `scripts/continued_raid_battle.rs`:
       - Beiron's party, command channel, GM or lone-player entry.
       - Zaken, Queen Ant, Orfen and Core, each death opening the portal
         zone to the next lair.
       - Glakias or Baium a second after Core, then Beiron with the day's
         trial item (the `DAILY_CONTINUED_RAID_GET_REWARD` flag the event's
         daily reset clears).
       - The ten-minute check after Zaken and the "Time left" window.
     - The scripts' shared bits moved out of their copies:
       `helpers::send_message_to_player`, `geo::distance::inside_radius_3d`
       (Java's strict `isInsideRadius3D`) and `QuestCtx::enter_instance_of`.
       `SevenSignsRBs` now uses the strict range, as Java does; it used to
       let a player standing exactly at 1000 in.
   - e4. Done (E12.4e4, 2026-11-05): `ClanDungeon` and
     `ClanDungeonRankingManager`. Quirks are in each module's docs.
     - New `scripts/clan_dungeon.rs`:
       - Koldrut Jay's entry for a level-3 clan leader's channel.
       - Langdre's countdown, the bandit waves every 30 kills, the boss
         after ten minutes.
       - Andish's bonus bosses for 5 or 10 ranking rewards.
       - 60 ranking points a minute to the group's leader.
     - New `game_loop/events/clan_dungeon.rs`: the ranking restored at
       boot, saved on each add, mailed to the top ten and wiped each Monday
       (`DbCommand::SaveClanDungeonRanking`, `ClearClanDungeonRanking`).
       It also answers the ranking window: `RequestDungeonRankingMyInfo` and
       `RequestDungeonRankingList` (`ExDungeonRankingMyInfo`,
       `ExDungeonRankingList`). Java's ranks follow its `HashMap` order, not
       the points, and the port keeps that.
     - `java_hash_order` now folds the id's high half into the bucket as
       `HashMap.hash` does. This matters only for ids of 65536 and up.
       `java_hash_insertion_order` keeps insertion order within a bucket.
     - `next_monday` moved to `time::next_monday_utc`, shared by both
       ranking managers. `QuestCtx::group_leader_of` gives any player's
       channel or party leader.
   - e5. Done (E12.4e5, 2026-11-05): `DwellingOfSpirits`. Quirks are in
     the module's docs.
     - New `scripts/dwelling_of_spirits.rs`:
       - Entry from npc 34258's page.
       - The Seal Stone's 30-minute start with the Ruips and spirits.
       - The 41% door rolls, each bringing its Spirit King and event
         triggers, one door beyond the kings killed.
       - The door and return zones, with the dwelling-wide "inside the hall"
         flag.
       - Animael after the fourth king, finishing the dwelling and sending
         a player out.
   - e6. Done (E12.4e6, 2026-11-05): `ValakasTemple` and its four helper
     scripts. Quirks are in the module's docs.
     - New `scripts/valakas_temple.rs`:
       - `ValakasTempleTeleport`: Parme's pages, and entry for a command
         channel of 15 to 100 (a GM brings their party).
       - `ValakasTemple`: the eleven statuses from saving the hermit to the
         last Ifrit, with the circles' event triggers and the clone spots.
       - `DummyIfrit`, `TombStone` and `ValakasHermit`.
     - Engine additions:
       - An instance spawn line's `count`.
       - Group `<territory>` blocks: an unlocated line spawns at a random
         point in them.
       - The NPC clone id (`NpcInfo`'s `CloneObj`).
       - The player-teleported script event.
       - `instances::group_name_of`.
     - SM consts 2102 and 13591.
   - e7. Done (E12.4e7, 2026-11-05): the Dream Dungeon's `DreamPriestess`,
     `GustavsManor` (with `Rascal` and `WoodHorse`) and `CatGuildsLair`
     (with `TeleporterCat` and `ElvenElderCat`). Quirks are in the modules'
     docs.
     - New `scripts/dream_dungeon/` (`mod.rs`, `gustavs_manor.rs`,
       `cat_guilds_lair.rs`):
       - The priestess's random dream for a party, its confirmation page,
         and the GM page.
       - The manor's run from Rascal to Gustav or his Steward.
       - The lair one boss in four, on template 999999's spawns.
     - Engine:
       - `InstanceSpawn` carries the template its line came from, so another
         template's group spawns into an instance (`spawn_group_of`).
       - Every entry condition the datapack uses is ported: `GroupMin`,
         `GroupMax`, `Party`, `PartyLeader`, `CommandChannel`,
         `CommandChannelLeader` and `Distance`, beside `Level`, `Reenter`
         and `NoParty`. Java's `sendMessage` order (the `html` page, the
         `message` text, the system message) is kept. Before this, a non-GM
         entry into any template declaring one of them was refused.
       - `enter_instance` takes the NPC the entry came through, and a failed
         condition's page is shown from the calling script.
     - SM consts 2096, 2101, 2103, 2104, 2185 and 2793.
   - e8. Done (E12.4e8, 2026-11-05): the rest of the Dream Dungeon.
     Quirks are in the modules' docs.
     - `BenedictsMonastery` with `HolyGrailsRaider` and `HolyGrail`.
     - `VentusTemple` with `VentusMaid` (the room rescue on her sight) and
       `BrokenBallista`.
     - `DraconidFortress` with `RedDraconidTraitor`.
     - The shared pieces in `dream_dungeon/mod.rs`: the Dream Watcher count
       with each dungeon's death lines, the delayed opening line, and the
       give-up when a dungeon has no monsters to mark.
6. The custom scripts. Batches: banking and delevel; `FactionSystem`;
   `Transmog`; `Wedding`; `FakePlayers` with `PvpFlaggingStopTask`; then the
   events `Elpies`, `Rabbits`, `Race`, `Deathmatch` and `CtF`.
   `NoblessMaster`, `NpcLocationInfo`, `SellBuff` and `TvT` were ported
   earlier. `listeners/ListenerTest` is skipped: it is `@Disabled` in Java.
   - f1. Done (E12.4f1, 2026-11-05): `BankingAutoConvert` and
     `DelevelManager`. Quirks are in the modules' docs.
     - `Custom/Banking.ini` gains `BankingAutoConvert` and
       `BankingAutoConvertAdenaLimit`; `Custom/DelevelManager.ini` is loaded.
     - `remove_exp_and_sp` now follows `PlayerStat.removeExpAndSp`: the
       `Delevel`/`DelevelMinimum` stop at the level's threshold, the 1-exp
       floor, and the "Your XP/SP has decreased" messages. `//remove_exp_sp`
       shares it.
   - f2. Done (E12.4f2, 2026-11-05): `FactionSystem` and its core arms.
     Quirks are in `scripts/faction_system.rs` and
     `game_loop/character/faction.rs`.
     - `Custom/FactionSystem.ini`; the Faction Manager (500); the side in
       `characters.faction`; Java's good/evil player maps.
     - The arms: the login greeting and colors, the create location, the
       select balance check, General/Shout/Trade/Whisper/PartyMatchRoom/
       World/HeroVoice chat (with `ChatRandomizer`), `/unstuck`, the faction
       guards (aggro, auto-attack, click), PvP (no flag, karma only within a
       side, no prison), the base respawn, and the PvP title ladder's gate.
     - `characters.title` and `title_color` are saved and restored. A
       level-0 player's colors come from the `User` access row (title
       `ECF9A2`, Java's `DEFAULT_TITLE_COLOR`) instead of the old Interlude
       capture.
     - `Custom/StartingLocation.ini` and `Custom/StartingTitle.ini` are
       loaded; a new character starts at a random creation point.
   - f3. Done (E12.4f3, 2026-11-05): `Transmog`. Quirks are in
     `scripts/transmog.rs` and `game_loop/character/transmog.rs`.
     - `Custom/Transmog.ini`; Zumzi (900009) with the board pages; the
       appearance collection (`character_transmogs`, by character or by
       account), filled as weapons and armor arrive.
     - An item's look is `item_variables` "transmogId", the first item
       variable the port reads and writes; `Item.removeFromDb` now deletes
       the item's variables.
     - The look replaces the item id in `ExUserInfoEquipSlot`, `ExCharInfo`,
       `GMViewCharacterInfo` and `CharSelectionInfo`. A transmogged
       equipable item is not tradeable, sellable or droppable.
     - Not ported, for the coverage audit: appearance stones
       (`ItemVariables.VISUAL_ID`) and the other item variables.
   - f4. Done (E12.4f4, 2026-11-05): `Wedding`. Quirks are in
     `scripts/wedding.rs` and `game_loop/character/wedding.rs`.
     - `Custom/Wedding.ini`; `CoupleManager` over `mods_wedding` (loaded at
       boot, kept with `AllowWedding`); the `Player` wedding fields and the
       `EnterWorld` couple lookup.
     - The voiced `.engage` (with the `USER_ENGAGE` confirm dialog and the
       infidelity punishment), `.divorce` and `.gotolove` (its checks, the
       escape animation and the delayed teleport).
     - Andromeda (50007), the Wedding Manager. A deleted character's couple
       rows go with it while `AllowWedding` is on.
   - f5. Done (E12.4f5, 2026-11-06): `FakePlayers` with
     `PvpFlaggingStopTask`. Quirks are in `game_loop/npc/fake_player.rs`
     and `data/fake_player_data.rs`.
     - `Custom/FakePlayers.ini`; the `<fakePlayer>` template block (no fake
       template loads or spawns with `EnableFakePlayers` off);
       `FakePlayerChatData.xml` with `//reload fakeplayerchat`.
     - `FakePlayerInfo` (the `ExCharInfo` layout) in place of `NpcInfo`, with
       the store sign; `Custom/PvpAnnounce.ini`, also used by the player kill.
     - Whispers and the chat answers (`FakePlayerChatManager`), `//fakechat`.
       Names are taken for create, friends, block list, mail, recommend and
       bot report. Party, trade, duel, friend, clan and couple-social requests
       are declined after 10 s.
     - Combat: the flag (`PvpFlaggingStopTask`, script value 1/2/0), PvP
       status for a player that hits or debuffs a fake, the
       auto-attackable rules, fake vs fake aggro, the karma/PvP kill on both
       sides, no exp/sp or event drop from a fake, the fake's own drops and
       pickup, its aggro pick, free shots, guard click, and the skill-see and
       raid-curse exemptions.
     - Not ported, for the coverage audit: the couple-social negotiation
       (`ExAskCoupleAction`), Say2's `SHOWDROPLIST`, following a fake on
       click, the `RealDamage` effect, `SkillCaster`'s "no buff on a monster
       without Ctrl", `admin_spawn_misc`, a monster's own template soulshots,
       and the camera admin commands.
   - f6. Done (E12.4f6, 2026-11-06): `Elpies`, `Rabbits` and `Race`.
     Quirks are in `game_loop/events/{elpies,rabbits,race}.rs`.
     - Java's `Event` on `QuestScript` (`is_event`, `event_start`,
       `event_stop`, `event_bypass`). `AdminEvents` is ported as written:
       `//event_menu`, `//event_start`/`//event_stop` (and their `_menu`
       forms) and `//event_bypass` reach any event script by name. TvT joins
       it.
     - Every event's `config.xml` schedule is loaded at boot, with Java's
       +5 s. `addSpawn` is now one shared function. `ChatType.MPCC_ROOM` (21)
       is added.
     - Not playable on this dist, as in Java: the Rabbits transformation
       (2428), Magic Eye (629) and the Race's Frog (6201) are missing from
       the Essence skill data.
   - f7. Done (E12.4f7, 2026-11-06): `Deathmatch`, and TvT re-synced to
     the Essence script. Quirks are in `game_loop/events/{deathmatch,tvt}.rs`.
     - `events/arena.rs` holds what the two write out identically:
       `canRegister` (now in Java's gate order), `BuffHeal` (with the
       `manager-combat.html` refusal), the screen banners (Java's styled
       `ExShowScreenMessage`), freeze/thaw, scoreboard, IP gate. `Player`
       gains `on_solo_event`.
     - Both events run on named quest timers (`EventTimer` and a new
       player-bound `EventPlayerTimer`); the eight `Tvt*` scheduler tasks are
       gone.
     - TvT now matches Essence: no start/stop guard, `RegistrationWarn`, the
       `TIME_LEFT` fight clock, the forfeit winner, Ghost Walking stripped on
       leaving the HQ, the kicked player's clock/scoreboard packets, NPC kills
       neither score nor respawn, and the roster is kept until the next
       start. The servitor-thaw deviation is dropped (Essence thaws them).
     - Offline trade checks `registered_on_event` and the skill transform
       condition loses its extra event leg, both as in Java.
     - Coverage-audit list: Java's other `isOnEvent()` sites
       (`Player.isAutoAttackable`, `Instance` eject time, restart point,
       friend invite, castle-war observer, teleport packets, call-PC/escape
       conditions, `PrecautionaryRestartManager`) and TvT's HQ bounce for
       servitors (`onEnterZone` takes any playable).
   - f8. Done (E12.4f8, 2026-11-06): `CaptureTheFlag`, and the inventory
     block. Quirks are in `game_loop/events/{ctf,tvt}.rs`.
     - CtF is TvT copied, so the TvT module is now the shared team engine:
       a `TeamEvent` config (`TVT`, `CTF`) per script, and `TeamState` for
       each (`world.events.tvt` / `ctf`). `events/ctf.rs` adds the flags,
       carriers, captures and the carrier death/logout/HQ returns, plus the
       red-only kill whisper. Team spawns are zone random points
       (`arena::random_zone_point`, which Deathmatch now uses too).
     - Both scripts listen on the two HQ zones, so the zone hook runs both
       (CtF first) for any participant, as Java's listeners do.
     - Java's `PlayerInventory.blockItems` / `canManipulateWithItemId`: the
       block is written into `ItemList`/`ExQuestItemList` and refuses use,
       unequip, destroy, crystallize, drop, auto-shot, pet equip/unequip,
       trade/store adds and the Unique Gacha currency. `getAvailableItems`
       windows (trade, deposit, freight, mail) leave blocked items out.
     - TvT kills now check the killer's score before the team point, as
       Java's throw does.
     - Deviation: Java equips a flag it never adds to the bag; the port adds
       it and takes it back out on unequip.
     - Coverage-audit list: `RequestCrystallizeEstimate` (no handler yet),
       the commission list and the hero-item sweep read `getAvailableItems`.

### E13 — Coverage audit (100% of the Java)
E12 closed every script folder: each Java class under `scripts/quests`,
`ai`, `events`, `instances`, `village_master` and `custom` has a Rust
counterpart, apart from `package-info`, `ListenerTest` and `LimitBarrier`
(both `@Disabled`). The census below (2026-11-06) compares the rest of the
Java with the port, by opcode where there is one and by class or data name
otherwise. A name match is only a hint, so each batch first confirms its gap
list against the code.

- **Client requests.** Java registers 155 main and 460 ex requests; the
  dispatch handles all but 9 main and 147 ex. Twelve of them have an
  empty-ish `runImpl`. The main ones: the three pledge-war replies,
  `ProtocolVersion` (lobby), `MoveWithDelta`, `RequestPledgeExtendedInfo`,
  `RequestChangePetName`, `RequestNetPing`, `GameGuardReply`.
- **Skill handlers.** The parser's own gap record (`SkillGaps`, asserted by
  `tools/tests/coverage_census.rs`) has 51 effect names in the Essence data
  with no port, over 185 reachable skills: `RealDamageResist` 250 uses,
  `SummonAgathion` 103, `RealDamage` 32, `GiveExpAndSp` 26, `ReduceDamage`
  19, `BlockSkill` 19, `BonusDropRate` 18, `VitalityPointUp` 16,
  `WorldChatPoints` 15, `GiveXp` 15, … (a first grep-based count said 43; it
  missed names that appear in Rust only as strings). 55 more exist in Java
  that no data names. Two `petEffects` scopes (`MaxHp`, `MaxMp`). Skill
  conditions: `TargetNotAffectedBySkill` and `OpSweeper`.
- **Other handlers, to confirm (likely ported under other names):** 17
  action/click handlers, 10 daily-mission handlers, 11 item handlers, 6 NPC
  bypasses (`FindPvP`, `UpgradeEquipment`, `ReleaseAttribute`,
  `PetExtractWindow`, `Rebirth`, `VoiceCommand`), 6 voiced and 11 admin
  commands, the `Universal` and `Petition` chat channels, 3 conditions.
- **Managers and data:** `RebirthManager`, `TreasureManager`,
  `MonsterRaceManager`, `ItemCommissionManager`, `MentorManager`,
  `AirShipManager`, `ZoneBuildManager`; `CombinationItemsData`,
  `RaidDropAnnounceData`, `BeautyShopData`, `PrimeShopData`,
  `AppearanceItemData`, `PetSkillData`, `FenceData`,
  `EquipmentUpgrade(Normal)Data`, `ShuttleData`, `SecondaryAuthData`,
  `EnchantItemOptionsData`, `ElementalAttributeData`, `AgathionData`,
  `DynamicExpRateData`, `CharacterStylesData`, the two localisation tables.
- **Not yet counted:** server packets, config keys, and the 210 red tests
  of the suite baseline (untriaged).

The batches, in order (each confirms its list, ports as written, and
re-runs the census line it closes):
1. Skill effects and conditions named in the data, in four parts:
   - 1a. Done (E13.1a, 2026-11-06): the stat effects and their readers, and
     the potion bonuses. The census is 51 → 35 names, learnable 1 → 0,
     reachable 185 → 167.
     - New stats, each with Java's reader: `LimitMp` (the regen caps for
       all three pools, MP absorb, the MP tick, `ManaHeal`, Cheat Death),
       `AddMaxPhysicalCriticalRate` (the playable P.Crit cap; NPCs are now
       uncapped as in Java, summons capped), `BonusDropRate`/`Adena`/
       `RateLCoin` (death drops and the drop-search board),
       `FishingExpSpBonus`, `ImmobileDamageBonus`/`Resist` and `RearDamage`
       (`doAttack`'s opening multipliers, `combat::do_attack_multipliers`),
       `FeedModify`, `WorldChatPoints` (`chat::world_chat_points`),
       `ElixirUsageLimit` (with the `Elixir` item handler, which had been
       folded into `ItemSkills`). `IgnoreReduceDamage` and
       `RealDamageResist` are registered; their readers come with 1c.
     - Potions: `EtcItemType::Elixir`; a potion/elixir item's skill carries
       `world.skill_item_potion` (immediate use) or `CastState.item_potion`
       (a cast), and its buff keeps `ActiveBuff.item_potion`. `Hp`, `Heal`,
       `HealPercent`, `Mp`, `ManaHeal`, `ManaHealPercent`, `Cp`,
       `CpHealPercent` and the three over-time heals add the
       `ADDITIONAL_POTION_*` bonuses as Java does (Potion Mastery's
       integer-division ×1 kept). `HealOverTime.onStart` sends `ExRegenMax`.
     - Parity fixes found on the way: `Heal` is the Essence handler (raw
       S80/S84 grade tiers, `isStatic` gate, `HEAL_EFFECT_ADD` before the
       crit's ×3, crit popups, skill 4051's message); `HealPercent` reads
       `HEAL_EFFECT`/`_ADD` and the recoverable cap; `Hp` sends its message
       and `Hp`/`Mp`/`Cp` use Java's int arithmetic; fishing rolls the XP/SP
       rates between min and max; the drop-search board is Java's full rate
       chain (herb, adena cap, premium, bonuses) and number formats.
   - 1b. Done (E13.1b, 2026-11-06): the instant player rewards
     `GiveExpAndSp`, `GiveXp`, `GivePetXp`, `GiveClanReputation`, `PkCount`,
     `VitalityPointUp`, `SayhaGraceSupport` and `ResetInstanceEntry`
     (`effects::support`). The census is 35 → 27 names, reachable 167 → 95.
     - Java's quirks kept: the exp/SP/XP/clan rewards credit the effector;
       `GiveExpAndSp` does nothing unless both amounts are set, and grants
       the bare `addExp` + `addSp` with a zero-bonus line; `GivePetXp` feeds
       the pet of the effected's `asPlayer()` (the `PET` target's owner);
       `ResetInstanceEntry` names an unknown template "null".
     - `addSp` now returns whether it took, which gates its UserInfo.
       `GiveSp` guards on alike-dead as Java does.
     - Vitality: `Player.setSayhaGraceSupportEndTime` with
       `ExUserBoostStat(VITALITY)` (new packet) and `ExVitalityEffectInfo`;
       `setVitalityPoints` and `VitalityPointUp` (1 s later,
       `ScheduledTask::VitalityItemsUpdate`) send the InventoryUpdate of
       the `VITALITY_POINT_UP` items.
   - 1c. The combat effects, in three parts.
     - 1c-1. Done (E13.1c-1, 2026-11-06): the damage effects `RealDamage`,
       `ReduceDamage`, `DamOverTimePercent`, `MagicalDamageByAbnormal` and
       `PhysicalDamageByTargets`, with the `RealDamageResist` and
       `IgnoreReduceDamage` readers. The census is 27 → 22 names, reachable
       95 → 94.
       - `ReduceDamage` joins `AbsorbDamage` as an `OnCreatureDamageReceived`
         listener (`effects::absorb_damage`, the last override winning).
       - `PhysicalDamageByTargets` is a `PhysicalSkill::ByTargets` kind of
         `physical_attack`: the crowd within 550 of the target scales the
         power, the shield rolls per repeat, no crit add, and the AoE term
         floors at 1.
       - `DamOverTime` now also sends `YOUR_SKILL_HAS_BEEN_CANCELLED_DUE_TO_
         LACK_OF_HP` and switches a toggle off when a tick would leave
         less than 1 HP, as Java does; the percent variant shares that path.
     - 1c-2. Done (E13.1c-2, 2026-11-06): the skill-control effects
       `BlockSkill`, `DisableSkill`, `ResistSkill`, `Synergy`,
       `CallSkillOnEnemyDeath`, `SkillTurningOverTime`, `HpCpHeal`,
       `ModifyVital` and `TransferHate`. The census is 22 → 13 names,
       reachable 94 → 89.
       - `BlockSkill` is the `ON_CREATURE_SKILL_USE` gate in the player
         cast request and the NPC `check_use_conditions`;
         `ResistSkill` (`isIgnoringSkillEffects`) gates all of
         `apply_skill_effects`.
       - `DisableSkill` locks the known skills on start
         (`cast::disable_known_skills`) and lifts them on exit.
       - `Synergy` and `SkillTurningOverTime` tick with the over-time
         effects; `CallSkillOnEnemyDeath` joins the kill triggers and reads
         the new `LastSkillUsed` component, which `call_skill_on_targets`
         sets as `activateSkill` does.
       - `HpCpHeal` shares `Heal`'s scaled-heal tail (`scaled_heal`) and
         spills the overflow into CP with sm 1405/1406; `TransferHate` is
         the first `reduceHate` caller, so the calm tail now runs.
     - 1c-3. Done (E13.1c-3, 2026-11-06): `AttackAttributeAdd`,
       `StatBonusSkillCritical`, the two `Exceeding*AttackSpeed`,
       `Disarmor`, `DamageEnabledByClass`, `ConvertItem`, `Compelling` and
       `BlinkSwap`. The census is 13 → 4 names, reachable 89 → 86.
       - `AttackAttributeAdd` is six gated stat modifiers, one per element,
         under the new `PumpGate::StrongestAttackAttribute`.
       - `StatBonusSkillCritical` adds a Java `BaseStat` ordinal to the new
         `Stat::StatBonusSkillCritical`, which the physical skill-crit roll
         now reads (`skill_crit_stat_bonus`) instead of always STR.
       - The `Exceeding*` merges are un-pumped (`StatCtx::merge_unpumped`)
         and last until the effector's next rebuild, as in Java.
       - `Disarmor` blocks the slot (`BlockedItemSlots`, checked by
         `UseItem`) and re-equips on exit; `ConvertItem` is
         `items::convert_weapon`; `BlinkSwap` shares `blink_to` with the
         summon dashes.
       - Java quirks kept: `DamageEnabledByClass`'s return neither
         terminates nor overrides, so it never blocks damage and only
         aborts the listeners after an earlier return; instant effects are
         never asked `canStart`, so `BlinkSwap` ignores line of sight and
         `TransferHate` (E13.1c-2) lost its effect-range gate.
   - 1d. Done (E13.1d, 2026-11-06): `SummonAgathion`/`UnsummonAgathion`
     with `AgathionData`, `Ride`, `TakeCastleStart`, the `petEffects` scope,
     and the conditions `OpSweeper`, `TargetNotAffectedBySkill` and
     `OpNeedAgathion`. Every skill census category is now 0 (effects 4 → 0,
     reachable 86 → 0), and `RECORDED_OUT_OF_SCOPE` is empty.
     - The agathion is `Player.agathion_id`, shown by the new
       `ExUserInfoCubic` (0x15A) and `ExCharInfo`. Cubic changes send the
       same pair now, through the extracted `broadcast_char_info`. Death and
       both olympiad clears reset the id.
     - `AgathionData` (64 items, 539 rows) gives the main skills from the
       first agathion slot and the sub skills from any slot, as
       `OptionSkills`. It hooks the equip/unequip change, a destroyed worn
       item, the login apply and both enchant paths
       (`items::agathion::set_item_enchant`).
     - `Ride` is `mounts::mount(npcId, type, useFood = false)`, now split
       from `mount_player`. The siege gate belongs to the `Summon` overload
       only, so the wyvern manager and `//ride` lost it, and `//ride` lost
       its feed clock.
     - `TakeCastleStart` announces through the new
       `siege::announce_to_player`, defenders only. `engrave` now uses the
       same helper, so the approval-pending clans stop hearing it.
     - `OpSweeper` is a real cast condition sending Java's lines (not
       spoiled / no priority rights / too old / inventory full + weight).
       The `Sweeper` effect is silent, as in Java. The spoil owner is
       `isInLooterParty`, so the command channel counts, and the slot count
       is one per loot line.
     - `<petEffects>` is not a Java `EffectScope`, so its effects are never
       built (`EffectScope::Pet`).
2. The handler lists above: actions, daily missions, items, bypasses,
   voiced/admin commands, chat channels, conditions. Confirmed on
   2026-11-06 by reading each Java handler against the port; 64 names had
   no match, and the gaps split five ways:
   - 2a. Item handlers. Live in the data: `BlessedSoulShots` (11 items, and
     the `BLESSED_SOULSHOTS` charge the damage formulas read), `BlessingScrolls`
     (4), `Calculator` (1), `ChallengePointsCoupon` (6), `NicknameColor` (5).
     No item uses `ChangeAttributeCrystal`, `CharmOfCourage`,
     `EnchantAttribute`, `FatedSupportBox`, `Harvester` or `SpecialXMas`.
     - 2a-1. Done (E13.2a-1, 2026-11-06): the shot system, re-ported from
       Java's `Creature._chargedShots` and its three `rechargeShots`
       overrides. `BlessedSoulShots` charges `BLESSED_SOULSHOTS`.
       - Every creature has a shot set: a player's `charged_shots`, a mask
         component for the others (`combat::charged`). Monsters spend the
         template's `<shots soul spirit shotChance spiritChance>` stock.
       - The item handlers follow Java: no grade check, and a use while the
         player's own shot is charged feeds the summons (`summonUseItem`)
         from the same stack. `Summon.rechargeShots` runs the owner's armed
         player and Beast items. A missing item is pruned silently; a short
         stack runs `disableAutoShot`. `RequestAutoSoulShot` is Java's
         order, with its store, requester and death guards.
       - `BroochJewel` (48 entries): the active ruby and sapphire swap the
         charge and `Attack` visuals, add to `SHOTS_BONUS` (sapphire for a
         non-Orc mage, ruby otherwise), and the sapphire adds to
         `calcManaDam`. The reduced-soulshot perk is parsed and rolled.
       - Timing is Java's: a skill spends its shot once, after every target
         (`activateSkill`), and recharges at `finishSkill`; channeling
         spends and recharges per target; a landed swing recharges at its
         end, `doAttack` recharges when uncharged, a weapon equip in a hand
         slot recharges and its removal runs `unchargeAllShots`, a summon
         recharges on spawn, and a queued skill recharges when its MP is
         there.
       - Damage: plain soulshot ×2, blessed ×4 for skills and auto-attacks
         (blessed is checked first on a swing); a blow takes either as ×2.
       - Java quirks kept: a failed NPC soulshot roll returns before the
         spiritshot half; the roll is `Rnd.get(100) > chance`;
         `RUBY_LV1` is never active; an onyx counts as both jewels; the
         Beast spiritshot is blessed only for items 6647 and 20334; an
         auto-shot toggle on a short summon stack always shows the
         soulshot line.
       - Left for later: the door swing still skips shots (2b), and the
         Rust summon model holds one servitor.
     - 2a-2. Done (E13.2a-2, 2026-11-06): `Calculator` (`ShowCalculator`
       0xE2), `NicknameColor` with `RequestChangeNicknameEmote` (0x20A,
       answered by `ExChangeNicknameEmote` 0x2C8), and
       `ChallengePointsCoupon` (six coupons, groups 1–3).
       - Java quirks kept: the three special title items index the colour
         table one higher than the rest; a `colorNum` of 0 or 1 passes the
         range check and throws after the item is spent and the title set,
         so the colour stays and nothing is broadcast; `canAddPoints` is
         strict, so a coupon landing exactly on the cap is refused; the
         coupon's destroy is unchecked.
     - 2a-3. Done (E13.2a-3, 2026-11-06): worn-item skills
       (`items::item_skills`). The parser splits typed `<skill>` rows from the
       untyped ones (`item_skills` held all of them before), and parses
       `equip_reuse_delay`.
       - Ported: `ItemSkillsListener` equip and unequip, with
         `giveSkillsToOwner` ahead of the equip; the destroyed-while-worn
         path; enter-world (`applyItemSkills`); the armor `ON_ENCHANT`
         grants of an enchant success; the unequip toggle sweep; and
         `ON_CRITICAL_SKILL`.
       - The inventory records the slot each item last left, for the
         agathion 2–5 gate on `ON_UNEQUIP`. Enchant and augment refresh a
         worn item through `refresh_worn_item`, which skips the listener.
       - Java quirks kept are listed in the module doc. Among them: a skill
         two worn armor pieces both grant leaves with either one; the
         config equip reuse overwrites the equip-delay stamp; and a removed
         passive drops its shortcuts.
       - Left: `ON_BLESSING` (2a-5); `ON_MAGIC_SKILL` and
         `isRemovedOnUnequipWeapon`, which have no data.
     - 2a-4. Done (E13.2a-4, 2026-11-06): boss dolls and the class change.
       - `EtcItemType::EnchtAttrRune`: the 247 dolls give their passives from
         the bag (`giveSkillsToOwner`/`removeSkillsFromOwner` plus
         `applyItemSkills`).
       - Java fires these from `Item.setOwnerId`/`setItemLocation`. The port
         keeps `HeldRunes` and reconciles it in `send_inventory_update`
         (which now takes `&mut World`), on the regen-period sweep and at
         enter-world.
       - `setActiveClass` removes every item skill and gives back only the
         worn items' and dolls' passives.
       - Still open from Java's class-change remove-all: the augment,
         relic, VIP and Aden lab grants in `OptionSkills`. Each has its own
         restore in Java (or none, for augments), so they go with the
         subclass batch.
     - 2a-5. Done (E13.2a-5, 2026-11-06): `BlessingScrolls` (four dist
       scrolls). With it, every live item handler in 2a is ported.
       - The item's blessed state is persisted as the `blessed` item
         variable, like the transmog look. It sets the item-list `BLESSED`
         mask and its trailing byte, the world exchange's blessed short and
         "Blessed " name sort, and the bless combat power counter.
       - The handler, the four `RequestBlessOption*` packets, their five
         answers and `BlessingChance` are ported. `BlessingRequest` is not
         an item request, so only an open enchant window refuses a scroll.
       - `ON_BLESSING` branches:
         - Equipping applies the item's own rows. The every-worn pass then
           adds every worn blessed item's rows whatever its enchant.
         - Unequipping removes another worn blessed item's passive when its
           conditions fail.
         - A bless on a worn item adds every row.
         - Taking the item off never removes its rows; a class change
           does.
       - Java quirks kept:
         - Nothing checks that the item is blessable.
         - A second scroll keeps the first request.
         - An already blessed item gets a delayed reopen.
         - A failure is answered with the success code.
       - Still dropped: the private store and store-review lists build
         their rows from `StoreItem`, which carries no blessed state (nor
         augments). The trade window now copies it.
     - Data drift: the repo's `dist/` predates the Java folder in 19 item
       files, 2 skill files and the enchant item data/groups; for example,
       Heavenly Cloak 99504 has no skills in the repo copy. The census test
       pins the repo copy: 3775 `ON_ENCHANT` rows here vs 3786 in Java.
   - 2b. Actions. `PlayerClick` (attack, follow, the cursed-weapon and
     control-blocked refusals, the locked-target check), `PetClick` and
     `SummonClick` (`PetStatusShow`, the non-owner attack/follow),
     `DoorClick` (the clan-hall/fort owner open-close `ConfirmDlg`),
     `ItemClick` (its message), `ArtefactClick` (no talk), the six
     shift-click handlers (door/item/static-object info, player and summon
     info), and `DecoyClick`/`TrapClick` (no decoy or trap entities yet).
     `AirshipAction` waits for batch 8; `TeleportBookmark` is empty in Java.
     - 2b-1. Done (E13.2b-1, 2026-11-06): the `Action` packet, `PlayerClick`
       and `PlayerShiftClick`.
       - `Action` checks, in Java's order:
         - A spectator gets "You cannot use this function in the spectator
           mode".
         - A `BOT_PENALTY` blocking action -4 gets the illegal-program line.
         - Then plain refusals: untargetable (GMs pass), another instance, a
           hidden object (GMs and a hidden player's party pass), a pending
           request to answer.
       - `PlayerClick`: a control-blocked clicker does nothing; a taunted one
         gets "Failed to change enmity". The second click:
         - walks to a store and opens it on arrival (`doInteract`);
         - otherwise attacks an auto-attackable player (the cursed-weapon
           level-21 rule still refuses);
         - otherwise follows.
       - The player follow is the new `PlayerIntent::Follow`: Java's
         `setIntentionFollow` refusals, then a pass a second re-walking to a
         fresh `Rnd.get(50, 100)`, given up past 3000.
       - `doInteract` quirk kept: a clicker who sells buffs opens nothing at
         an ordinary sell store, because the buff menu needs the seller to
         sell buffs.
       - A GM's shift-click on a player selects them and runs
         `//character_info`.
     - 2b-2. Done (E13.2b-2, 2026-11-06): `NpcClick`, `NpcShiftClick`, the
       NPC classes' own `onAction`, `PetClick`, `SummonClick` and
       `SummonShiftClick`, all behind one dispatcher (`npc_on_action`). An
       interact walk that arrives re-runs the same dispatcher, as
       `Player.doInteract` does.
       - The `Action` head now refuses a `targetable="false"` template (GMs
         pass). The taunt check moved into `canTarget`, so a GM's
         shift-click on an NPC ignores it, as in Java.
       - `NpcClick`: control-blocked and taunt refusals; the last folk NPC
         on every click; no attack on a corpse. The talk stops a moving
         player in reach and a player talking to a moving NPC; it stamps
         `updateNotMoveUntil` and follows a fake player in sight.
       - Own `onAction` overrides:
         - `Guard`: attacks when on the aggro list; last folk NPC only on
           a talk.
         - `Defender` and `FortCommander`: never talked to; attack needs a
           height gap under 600.
         - Towers: height gap under 100 and line of sight.
         - `TamedBeast`, `SiegeFlag`: no `ActionFailed` on a select.
         - `FriendlyNpc`: talks, never attacks.
         - Terrain objects and effect points: a bare `ActionFailed`.
         - `ArtefactClick`.
       - `PetClick`/`SummonClick` send the new `PetStatusShow`. A summon is
         now as auto-attackable as its owner (`Summon.isAutoAttackable`).
         A GM's shift-click on a summon runs `//summon_info`.
       - `NpcTalkBlockingTime` is live: `MoveToLocation` and the in-vehicle
         move refuse a non-GM with "You cannot move while speaking to an
         NPC" until the stamp passes.
       - `canInteract` has Java's full list: casting, dead or faking death,
         seated, store mode, strict 3D range, same instance. Shop packets
         and `RequestPrivateStoreSell` use the radius alone, as Java does.
       - Fixed: the summon type was inverted. Java sends pet 2 and servitor
         1 in `PetInfo` and the party window.
       - The click path's attack intent no longer requires auto-attackable;
         Java's `setIntentionAttack` checks nothing, and each handler
         decides.
       - Not ported: decoys and traps never spawn in the port, so
         `DecoyClick`/`TrapClick` have no target.
       - Follow-ups found:
         - The bypass router uses `canInteract` where Java's `npc_` bypass
           wants `isInsideRadius2D` (done in 2c-1).
         - `RequestPackageSend` has a freight-NPC range check that Java
           lacks.
         - `MoveToLocation` lacks the overload refusal.
         - `PetDelete`, `PetStatusUpdate` and `ExPartyPetWindow*` are never
           sent (batch 10).
     - 2b-3. Done (E13.2b-3, 2026-11-06): `DoorClick`/`DoorShiftClick`,
       `ItemClick`/`ItemShiftClick`, `StaticObjectClick`/
       `StaticObjectShiftClick`, in `combat/object_click.rs`.
       - Doors:
         - The `Action` head refuses a `targetable="false"` door template
           (GMs pass). The test helper's door now defaults to targetable, as
           Java's template does.
         - A clan-hall owner, or a fortress owner outside a fortress siege
           (`BY_SKILL` doors), walks to the gate or gets "Would you like to
           open/close the gate?". The new `DoorRequest` and the `DlgAnswer`
           arm open or close the door while it is still the target.
         - A GM's shift-click selects the door and sends a targetable
           `StaticObjectInfo` and `doorinfo.htm`.
         - The door `StaticObjectInfo` now carries current HP, the damage
           grade, and the GM targetable flag on `sendInfo`.
         - The interact walk re-runs `DoorClick` on arrival.
       - Ground items:
         - The mercenary-ticket refusal now uses Java's sm 654 name, selects
           the ticket, idles the player, and sends one `ActionFailed`.
         - A non-GM shift-click picks up like a click.
         - A GM's shift-click shows the item info page instead.
       - Static objects:
         - Town maps send the new `ShowTownMap` (texture and map coordinates
           now parsed).
         - Signboards open their page.
         - Out of reach the player walks over and nothing happens on
           arrival (`thinkInteract` skips static objects).
         - A GM's shift-click sends the info page.
       - Not kept: `isEnemy` in the door `StaticObjectInfo`. Also the per-player
         targetable variant of `Door.broadcastStatusUpdate` (GMs, castle and
         fortress doors). Both go to the batch 10 server-packet census.
       - The fortress flag pole's mesh index is not modelled.
       - `essence_boss_tests::the_last_ifrit_comes_through_the_circles` is
         flaky (an unpinned `world.roll` picks the clone spot; about 1 run in
         15 fails alone).
   - 2c. Bypasses and chat.
     - 2c-1. Done (E13.2c-1, 2026-11-06): `RequestBypassToServer` and
       `RequestLinkHtml` parity, the html action cache, and the bypass
       handlers `PetExtractWindow`, `UpgradeEquipment`, `VoiceCommand` and
       `TutorialClose`.
       - The html action cache (`client/html_actions.rs`, on the in-game
         session): every `NpcHtmlMessage`, `NpcQuestHtmlMessage`,
         `TutorialShowHtml` and `ExPremiumManagerShowHtml` records its
         `bypass` and `link` actions and its origin as it is sent, as
         Java's `AbstractHtmlPacket.runImpl` does. `sendCBHtml` records the
         board's. `disableValidation` (the clan notice, the hero diary, the
         GM error page) records nothing.
       - `RequestBypassToServer` in Java's order:
         - An empty bypass disconnects the client.
         - Outside the non-html prefixes, a bypass must be cached, and its
           window's origin within 250 (3D, inclusive). The origin becomes the
           handler's target, replacing the last-folk-NPC stand-in.
         - The `ServerBypass` flood protector is charged after validation,
           so it moved out of the dispatch table into the handler.
         - New routes: the community board by Java's handler command lists
           (with `HomeBoard`'s config-gated customs), `come_here` for GMs,
           `item_`, `menu_select` (no listener, so nothing), `pccafe`.
         - `npc_` parses the id as Java does, needs the NPC within 250 in
           2D (strict), and always ends in ActionFailed. The NPC classes'
           overrides (`VillageMaster`, `Teleporter`, `RaceManager`,
           `PetManager`, the last two now gated on their class) run without
           `canInteract`. The shared handler table needs it.
         - The handler table is shared by `npc_` and bare bypasses. Handlers
           that need an NPC target do nothing without one.
         - A GM gets Java's error page where Java's router throws (an `npc_`
           id past `int`, a bad `_olympiad` or `pccafe` number), without the
           stack trace.
       - `RequestLinkHtml` validates `link <path>`, range-checks the origin,
         serves the page under the origin's id with no `%objectId%`
         substitution, and sends "My Text is missing" for a missing file.
       - The voiced commands moved into `chat::use_voiced_command`, shared by
         the chat line and `voice .<command>`.
       - Fixed:
         - The dye NPCs' `Script SymbolMaker Draw`/`Remove` buttons did
           nothing (the port answered `Draw` only on the `npc_` path). They
           are now the script's events.
         - `is_merchant` now covers all of Java's `Merchant` subclasses
           (`PetManager`, `Teleporter`, `FortManager`, `FortLogistics`).
         - The hero diary went out under the player's id; Java sends 0.
       - Java quirks kept:
         - A `$` in a cached bypass matches any bypass starting with the
           part before it.
         - An empty cached action drops every bypass that reaches it.
       - Not kept: `buildHtmlLinkCache` loops forever on an empty or `..`
         link; the port skips it.
       - `SkillList` and `Wear` are registered in Java, but no html in the
         dist emits them, so validation drops them first.
       - Moved: `ReleaseAttribute` lists items with attributes, so it goes
         to batch 4 with the attribute systems.
       - For batch 7 (Olympiad UI): `_match` (`Hero.showHeroFights`, which
         needs `Hero.loadFights`), `OlyManager.onCommand`'s refusals, and
         the dualbox page that reads `getLastHtmlActionOriginId`.
       - The test bypass wrapper seeds the cache with the command and the
         last folk NPC as origin. Two test fixtures now disable the flood
         protector like `test_world`.
       - `shared_zone_tests::load_builds_both_permanent_instances`,
         `closing_ejects_despawns_and_arms_the_reopening` and
         `essence_area_tests::kerr_keeps_three_on_distinct_spots` fail on
         Friday after 22:00 (they read the wall clock). They fail the same
         on the previous commit.
     - 2c-2. Done (E13.2c-2, 2026-11-07): `Say2` and all fifteen
       `handlers/chat/channels/*` handlers in Java's order, the snoop and
       message refusal. Quirks are in `game_loop/social/chat/mod.rs`.
       - `ChatType` has every Java constant. An unknown id or empty text
         disconnects; a channel without a handler is dropped.
       - `Say2`'s chat-ban notice is sm 966, and the minimum-level gates moved
         into the handlers. A GM's petition line becomes `PETITION_GM`.
       - Each handler's own chat-ban check (reached only by a `.` line) and
         jail check (sm 147, GM escape) are ported. That gives party, clan,
         match-room and command-channel chat the jail check they lacked.
       - Party, clan and command-channel chat skip a member who blocks the
         speaker; alliance chat does not.
       - General chat measures 1250 in 3D within the instance. Voiced
         commands run inside `ChatGeneral`, after the say filter, with Java's
         command/params split.
       - Shout and Trade use the map region's location id and the instance,
         and the `GlobalChat` flood protector on the `GLOBAL` branch. Trade's
         region branch reads `GlobalChat` (kept).
       - Whisper: a silenced receiver reads as not online, then a jailed
         receiver, a chat-banned receiver, an offline shop, the faction, the
         level gate with the whisperers list, the block list, and the
         silence-mode exclusions. The mask now carries the clan, alliance
         and GM bits.
       - `ChatUniversal` (premium, its own reuse map) and `ChatPetition`
         (sm 745 outside a consultation) are new.
       - Message refusal (`RequestBlock`'s all-block) is its own flag, apart
         from the GM silence mode; the chat-block icon reads all three.
       - The snoop follows what the snooped player receives
         (`CreatureSay.runImpl`), including announcements, and forwards the
         line before the `Snoop`.
       - Not ported yet: the castle-war mercenary
         silence (batch 7), the hidden Olympiad and transformation names
         `getVisibleName` returns, mentoring's whisper bit (batch 6), and
         `setHiding`'s silence mode (2d, with `AdminHide`).
       - The n60 baseline file is gone from the scratchpad; runs now compare
         against run 205.
     - 2c-3. Done (E13.2c-3, 2026-11-07): the voiced commands and
       `FindPvP`. Quirks are in `game_loop/social/chat/mod.rs`,
       `combat/find_pvp.rs` and `combat/death/progression.rs`.
       - `VoicedCommandHandler`'s registry: the key is the command up to its
         first space, and a handler exists only when `MasterHandler`'s config
         gate registered it. A registered command is swallowed even when its
         handler ignores it (`.online ` with a trailing space). Each handler
         gets the command as typed and Java's null params.
       - `ExperienceGain` (`.expoff`/`.expon`, always registered) is the
         `EXPOFF` variable. `PlayableStat.addExp` stops for a living player
         with it on, and `EnterWorld` repeats the reminder.
       - `PlayerStat.addExp`/`addExpAndSp` are in Java's order. An access
         level without `gainExp` gains nothing. The message follows what was
         added: "acquired S1 SP" (331), "acquired S1 XP" (45, new) or the
         bonus line. `addExp`'s "success" at the cap or below zero is kept.
       - `ChatAdmin` (`.banchat`/`.unbanchat`) has its usage lines, refusals,
         the `NO_CHAT` visual and `sendSysMessage`'s `SYS` form.
       - `.offline` in Essence's form: the prisoner refusal, then
         `PlayerAction.OFFLINE_TRADE` with the `S1_3` "Do you wish to exit and
         continue trading?". `DlgAnswer` answers it first among the `S1_3`
         owners, with `canLogout` and the vehicle check now included. The old
         `DO_YOU_WISH_TO_EXIT_THE_GAME` path is gone.
       - `FindPvP` (`Custom/FindPvP.ini`, off on this dist) is in full: the
         busiest flagged spot, the clan/ally outnumber refusal, the ±150
         teleport, spawn protection and the flag.
       - `Wedding` matches with `startsWith` and `AutoPotion` ignores
         commands it doesn't know, as Java does.
       - The test parser for `CreatureSay` reads the whisper mask only for a
         player sender, as Java writes it.
     - 2c-4. Done (E13.2c-4, 2026-11-07): the client drop window and
       Essence's `NpcViewMod`. Quirks are in `game_loop/npc/view.rs`.
       - `NpcDropListUtil`: `getDropList` (death drops, then each group's
         lines with the group chance folded, sorted by item id),
         `getDropRates` (config, premium, then the drop-bonus stats) and
         `sendMonsterDropList`. A line with no item template or a zero rate
         is left out.
       - `ExMonsterDropList` (`EX_UI_FEATURES` sub 0x01): the NPC id plus
         1 000 000, a Drop tab and a Spoil tab, the chance as `0.####%`.
       - `Say2`'s `UI_EVENT=SHOWDROPLIST;<npcId>` opens it for the targeted
         NPC when the id matches, for a GM or with `AltGameViewNpc`.
       - `NpcViewMod dropList` now opens that window whatever its scope, and
         the info window has the single "Show Drop" button. The old
         community-board drop page and its paging are gone.
       - The info window's attribute block reads the NPC's attack element
         (the first strongest power) and its six resistances. The respawn
         line keeps `Spawn`'s `max(1, delay ∓ random)` and the raid
         multipliers Java applies to every NPC.
     - 2c-5. Done (E13.2c-5, 2026-11-07): `ChangePassword` and Essence's
       `canLogout`.
       - `.changepassword` (`Custom/PasswordChange.ini`'s
         `AllowChangePassword`, off on this dist): without params the
         `mods/ChangePassword.htm` form (a 404 page when missing); with them
         Java's three refusals (all fields, the repeat, 3 to 30 chars), then
         `ChangePassword` (0x0B) to the login server.
       - The game side now reads `ChangePasswordResponse` (0x06) and tells the
         named player (an offline shop included) the message.
       - The login server follows Essence's order: the update matches the
         current hash, and only when it changes nothing does the stored hash
         tell "doesn't match" from "unsuccessful". A database error answers
         nothing. `accounts::set_password` became `set_password_matching`.
       - `canLogout`: an open enchant window (the only item request ported so
         far), the attack stance with `GMRestartFighting`, and an event
         registration or participation. The subclass lock spans one call on
         the game thread, so it is never seen.
     - 2c-6. Done (E13.2c-6, 2026-11-07): `OfflinePlay` and
       `DisconnectAfterDeath`.
       - `.offlineplay` (`Custom/OfflinePlay.ini`'s
         `EnableOfflinePlayCommand`, off on this dist): Java's refusals, the
         `S1_3` confirmation and its `DlgAnswer` re-check, then
         `startOfflinePlay`. That covers the two per-IP caps (a real
         `OFFLINE_PLAY` count, freed by any login from the address),
         `LeaveWorld`, the name colour, one abnormal effect and the stored
         rows. The login announcement is sent when one is configured.
       - An offline player keeps a session that reaches no one: the detached
         one, or a clientless one (`Session::without_client`, ids counting
         down from `u32::MAX`) for a player restored at boot. Auto play and
         auto use go on through the client-id paths. The socket closing only
         tells the login server. `Player.offline_play` tells detached from
         restored for the `isOnlineInt()` readers (auto potions, the arena).
       - `OfflinePlayTable`: the store, the removal (auto play stopping,
         character select), the boot restore with the settings and the
         `AssistLeader` parties, and the groups stored at shutdown.
       - `CharacterSelect` now removes a character still in the world (an
         offline shop or player) before anything else. Then come the
         access-below-0 close, the premium offline-play cap, and the in-game
         cap (offline players not counted, Java's `getLimit` in the html).
         `CharSelectionInfo` removes the account's offline players with
         `OfflinePlayDisconnectSameAccount`.
       - `net::is_in_offline_mode` (a shop or an offline player) for PC café
         points, shadow-item mana, the arena roster, the catacomb offer
         (whose `hasOtherDialog` now also counts `.engage`, `.offline` and
         `.offlineplay`), and the admin client lines. Offline players' pets
         and servitors attack without the action. The attendance sharing and
         the hunt pass account check are skipped only with both
         `…DisconnectSameAccount` switches on.
       - `DisconnectAfterDeath` (on in this dist) was missing. It now sends
         `ExFieldDieLimitTime(3600)` on death and `(0)` on revive, and the
         corpse is disconnected with "60 min. have passed…" (5256). The
         timed-zone corpse clock moved into the same task (`PlayerDecay`).
         `OfflinePlayLogoutOnDeath`'s ten seconds ride on the same two gates.
       - `net::store_and_delete` (`Disconnection.storeAndDelete[With]`) and
         `net::spawn_stored` (the shops' boot spawn, now shared) are new. The
         logout tail and the login-server logout lost their duplicate copies.
     - 2c-7. Done (E13.2c-7, 2026-11-07): `Lang` and multilingual support
       (`Custom/MultilingualSupport.ini`, off on this dist).
       - `data::localisation` loads the five `data/lang/{lang}/` tables with
         Java's quirks. A system message or npc string id the client strings
         lack aborts that language's file; `el`'s first npc string, 25801,
         does this, so no `el` npc strings load. The item names file is named
         `ItemNameLocalisation.xml` in Java but shipped as `ItemNames…`, so
         it never loads. The builders format the way Java does: `$s0`
         aborts, a lone `$sN` returns `params[0]` or "null", list params
         print as "[a, b]", and `int[]` params print as "[I@0".
       - The player's language (`setLang`) is chosen at `EnterWorld` and for
         a restored offliner, and stored in `characters.language`. The
         session carries it. `Session::send` rewrites `SystemMessage`,
         `NpcSay` and `ExShowScreenMessage` the way their `writeImpl` does.
         The broadcast helpers write a packet once, in the first recipient's
         language (Java's `sendInBroadcast` cache), through
         `broadcast::Shared`. `NpcInfo` is built per viewer with the
         localised name and title.
       - Html is read from `data/lang/{lang}/` first. `sendMessage` text
         goes through `SendMessageLocalisation`, and the raw `S1_TEXT` sites
         were moved onto the helpers (the duplicate wrappers are gone). Also
         localised: the damage lines' target and attacker names, the world
         exchange name sort, the quest list labels, and Golden Wheel's ru/en
         lines (nothing is sent for other languages, as in Java, where they
         throw).
       - `.lang` lists the allowed languages. `.lang <code>` sets one; a bad
         code still resets to the default before the error page, as in Java.
         After a set, every localised NPC in the world is deleted for the
         player and its `NpcInfo` sent again a second later.
         `//reload localisations` is ported. `CheckHtmlEncoding` is off when
         multilingual support is on.
       - `commons::util::java_split` replaces the two private copies.
     - 2c-8. Done (E13.2c-8, 2026-11-07): the all-online sends against Java.
       - The port's own loops over the in-game players all match Java: each
         is a zone send or one packet per player, which Java writes per
         client too. The 51 `broadcast_to_all_online` calls were checked
         against their Java sources. Two are `World.getPlayers().forEach(
         sendPacket)` in Java, so each client gets them in its own language:
         the fortress victory line and the Santa banner. They now go
         through the new `World::send_to_all_online`.
       - Mismatches found along the way and fixed:
         - The castle siege end played an extra sound.
         - Its winner line now names the castle as text (Java's
           `addString`), not as a castle id.
         - The boss spawn banner now shows for 10 s, not 5.
       - Admin sends that were not Java's:
         - `//announce`, `//announce_crit` and `//announce_screen` are one
           handler. They send `ANNOUNCEMENT` and `CRITICAL_ANNOUNCE` chat
           lines (not system message text), use Java's syntax line, and
           return `gm_menu.htm`.
         - `//worldchat` has `shout` (world chat to everyone who does not
           block the GM, each word followed by a space), `see`, `set`, and
           the help lines.
         - The shutdown countdown sends system message 1 with the seconds.
           The abort is an announcement naming the mode, and nothing is sent
           at zero.
     - 2c-9. Done (E13.2c-9, 2026-11-07): `AnnouncementsTable` and
       `//announces` (`game_loop::social::announcements`).
       - The `announcements` rows load at boot. A migration adds the two
         rows Essence's `announcements.sql` ships.
       - Entering players are sent the `NORMAL` lines, then `CRITICAL`, then
         the event lines in their period, under the player's own name.
       - `AUTO_NORMAL` and `AUTO_CRITICAL` rows run on a timer: `initial`,
         then every `delay`, `repeat` times, each line to everyone online.
       - The long-time events' enter lines now live in the same table, with
         object ids (Java's `IdManager`), so the list shows them.
       - `//announces` has `add`, `edit`, `remove`, `restart`, `show` and
         `list` (eight to a page) on the community board pages, with Java's
         messages and quirks:
         - A stored `repeat` of 0 never fires.
         - An edit does not restart the timer.
         - The seconds wrap in `int` on add.
         - An event line cannot be edited.
         - A stored `EVENT` row is skipped on load.
       - `commons::util::is_numeric` (`StringUtil.isNumeric`) replaces the
         bypass parser's copy.
     - 2c-10. Done (E13.2c-10, 2026-11-07): `Shutdown`,
       `ServerRestartManager` and `PrecautionaryRestartManager`
       (`game_loop::upkeep::shutdown`, `upkeep::restart`).
       - The countdown steps once a second over Java's static fields. It
         sends the marks, sets the login server status `DOWN` at 60 s or
         less, and stops the server at zero.
       - An abort restores the status (`GM_ONLY` or `AUTO`) when it was
         `DOWN`, then sets `AUTO`. Once the countdown has finished, an abort
         only logs.
       - Java's quirks are kept:
         - The abort line reads "Server aborts aborting ...".
         - A second countdown runs beside the first, over the same seconds.
         - A later abort announces again.
       - `//server_shutdown` and `//server_restart` parse the rest of the
         command as Java's `substring` does. With no seconds they show
         `shutdown.htm` (players, memory, game time); with bad seconds, the
         usage line and the form.
       - The scheduled restart follows Java's single mutating calendar:
         - It is lenient, so "25:00" is 01:00 the next day.
         - A bad entry drops the whole schedule.
         - It is armed once, with no re-arm.
         - Entering players get "[SERVER] Next restart is scheduled at ...".
         - `ServerRestartDays` keeps only all-digit pieces.
         - Times are UTC.
       - The precautionary restart is ported, with the
         `PrecautionaryRestartCpu` and `Memory` keys. CPU comes from
         `/proc/stat`, memory from the resident set, and the busy check
         matches Java's.
     - 2c-11. Done (E13.2c-11, 2026-11-07): the `SchemeBuffer` NPC and
       `SchemeBufferTable` (`game_loop::npc::scheme_buffer`,
       `data::scheme_buffer`).
       - Thiago (50008) has his pages: the manual lists by category, Heal,
         Auto Buff (the fighter or mage group), Remove Buffs, and the
         schemes. Schemes are created, edited by category and page, used on
         the player or the summons, and deleted.
       - The fee is `BufferStaticCostPerBuff` per skill, or the skills'
         prices, in `BufferItemId`.
       - The registry keeps Java's rules:
         - The higher level wins across categories.
         - Categories are matched without regard to case.
         - The two auto-buff groups are left out of the tabs.
       - Schemes are kept in case-insensitive order, with the scheme cap
         applied at load too.
       - The Java quirks are listed in the module doc: free manual buffs,
         any existing skill selectable, level 1 on the edit page.
       - The community board's `_bbs_buff_scheme_*` came from another
         chronicle (Essence's `HomeBoard` has no schemes) and is gone.
       - Not ported, because Essence never reaches them (recorded in
         `client/bypass.rs`):
         - `Doorman`, `FortDoorman`, `CommissionManager` and
           `FortLogistics`: no templates.
         - `FortManager`: the Orc Fortress gatekeeper's talk is the
           script's, and no page carries its bypasses.
         - `Fisherman`'s `FishSkillList`: on no page.
       - The `validateHtmlAction` stand-ins are gone from
         `FrostLordCastleZone`, `GardenOfAuthority` and `SevenSignsRBs`.
         Frost Lord's bypass listener now runs the event with no NPC, as
         Java's does. `SevenSignsDungeons` already looked up the NPC as
         Java does, and only its doc changed.
     - 2c is complete. Next: 2d.
   - 2d. Admin. Sub-batches: 2d-1 the GM reply form; 2d-2.. the existing
     handlers audited against Java one group at a time (the port has about
     230 GM reply lines that are in no Java handler, so their text and
     behaviour are the audit's to fix); then the missing handlers:
     `AdminAdenLab`, `AdminAugment`, `AdminCamera`, `AdminElement`,
     `AdminFightCalculator`, `AdminFortSiege`, `AdminGoto`, `AdminHelp`,
     `AdminOlympiad`, `AdminRegions`, `AdminZoneBuild`.
     - 2d-1. Done (E13.2d-1, 2026-11-07): `Player.sendSysMessage` is
       `helpers::send_sys_message` (it moved out of chat). With
       `GMStartupBuilderHide` it sends a `SYS` line on general chat;
       otherwise it sends an ordinary message. Both forms are localised.
       Every admin reply that Java sends with `sendSysMessage` now goes
       through it. The script matched each port line to its Java template,
       and the non-literal lines were picked by hand. The lines Java sends
       with `sendMessage` stay plain: the unknown command, the missing
       access rights, the lines sent to the target's client, and the
       ones in castle, character, cursed weapons, editchar, effects,
       instance, items, points, premium, skills and hero. `//targetsay`
       is Java's: a player speaks on `GENERAL` and anything else on
       `NPC_GENERAL`. The text is the command past its sixteenth
       character, spacing kept. The target is checked before the usage
       line.
     - 2d-2. Done (E13.2d-2, 2026-11-07): the moderation handlers follow
       Java: `AdminKick`, `AdminDisconnect`, `AdminGmChat`,
       `AdminChangeAccessLevel`, `AdminGm`, `AdminTarget`,
       `AdminPunishment`, `AdminHwid`, `AdminRepairChar`,
       `AdminServerInfo`, and `AdminMenu`'s kick and ban buttons.
       - Their lines, silences and parsing are Java's, quirks included:
         `//kick_non_gm <name>` also kicks the name, `//gmchat`'s text is
         read from a fixed offset, `//changelvl` splits on single spaces,
         and a GM may snoop on themselves.
       - The punishment shortcuts are permanent and go through
         `punishment_add`/`punishment_remove`, with Java's reasons.
         `//ban_hwid` and `//unban_hwid` are new.
       - CHARACTER keys are resolved through the offline name table. The
         expiration is digits or `-1`. Loopback and game-server addresses
         are refused for IP bans. The info page prints dates and the name.
         Adds and removes go to the GM audit.
       - A BAN sets the access level: an account's goes to the login
         server, a character's to the database. `getByName` ignores case.
       - `//changelvl` reaches offline characters, and negative levels ban.
       - `//hwid` and `//serverinfo` are pages. The JVM figures are
         replaced by process ones.
       - `//repair` says nothing and also runs for online characters.
       - Dropped as non-Java: `//ban`, `//unban`, `//chatban`,
         `//chatunban`, `//partyban`, `//partyunban`, `//ban_party`,
         `//unban_party`, `//login_ban` and `//login_unban`.
       - `Config::combat` now carries the loaded `Server.ini`. Before
         this, the game loop read the defaults.
     - 2d-3. Done (E13.2d-3, 2026-11-07): `AdminExpSp`, `AdminLevel`,
       `AdminVitality` and `AdminEnchant` follow Java.
       - `//add_exp_sp` and `//remove_exp_sp` read their values from fixed
         offsets, so `//add_exp_sp_to_character` says the usage line
         before its page. The removed SP is an `int`, and the page names
         the class.
       - `//add_level` needs a playable target and refuses past the top.
         Its exp is synced into the level's row, and a pet target goes
         through `PetStat.addLevel`.
       - `//set_level` needs a player target. It moves the exp by the
         difference, says how much, and fills HP, MP and CP.
       - `//set_vitality` keeps the GM lines asked for in GitHub #8. The
         target now hears Java's lines, and a value that is no number
         sets 0.
       - `AdminEnchant` gains the hair, brooch, jewel, bracelet, agathion
         and talisman slots, and the `//agathion`, `//talisman` and
         `//jewels` pages. Its value is parsed as Java's, an empty slot or
         a second slot of a two-slot item says nothing, and no page
         follows a slot command. The over-enchant caps apply to a non-GM,
         and both sides hear the change by the item's name.
     - 2d-4. Done (E13.2d-4, 2026-11-07): all 37 `AdminEditChar`
       commands live in `editchar.rs` and read Java's `substring` offsets.
       - The quest editor moves to `quests.rs` (`AdminShowQuests`). The
         port-only `//setsubclass` and `//changesubclass` and the
         quick-box name fallback are gone.
       - The commands act on the target, as Java's do. Kept quirks:
         - With nothing targeted, `//setreputation` and `//setpk` print
           their usage line, and `//partyinfo` does nothing.
         - `//setnoble` and `//current_player` match on an exact `equals`.
         - `//rec` and `//setfame` report the number typed.
         - An offline `//remove_clan_penalty` runs Java's malformed SQL
           and only logs.
       - `EnterWorld`'s route trace is read. It is kept per connection
         for `//tracert` and `//strict_find_dualbox`, and sent to the
         login server as `PlayerTracert`.
       - The character lists:
         - They sort by a new `Player.uptime` and page through Java's
           `PageBuilder` form.
         - `charinfo` and `charedit` carry every Java field, including
           regen through the port's own formula.
         - `//find_account` lists the session's account characters.
       - `//setclass` runs Java's appearance rules, disarm, effect and
         skill wipe, reward and save.
       - `//settitle` gets `Creature.setTitle`'s icon and length rules.
       - `//changename` checks offline names and fixes the name table.
         The periodic save now writes `char_name`.
       - `//set_hp`, `//set_mp` and `//set_cp` take any creature through
         a port of `setCurrentHp` and its siblings. Zero HP no longer
         kills.
       - `//summon_setlvl` goes through new pet `addExp(long)` and
         `removeExp` ports.
       - `//setparam` matches Java's `Stat` names and values (208 of 242
         modelled).
       - `EnableFameSystem` is loaded.
       - Gaps:
         - A fixed stat on an NPC is stored but not read (NPC stats come
           from buffs).
         - The panels' `%ai%` is derived from sit, cast, follow and move
           state.
     - 2d-5. Done (E13.2d-5, 2026-11-07): `AdminAdmin`, `AdminOnline`,
       `AdminTargetSay`, `AdminMessages`, `AdminAnnouncements`,
       `AdminHtml`, `AdminDebug` and `AdminTest` follow Java.
       - New commands:
         - `//checkolympiad`: Java's info page.
         - `//olympiad_start` and `//olympiad_stop` use new
           `Olympiad.startCompetitionNow` and `endCompetitionNow` ports.
         - `//olympiad_participants`.
         - `//msgx`, which only the master level reaches.
         - `//loadhtml`, which reads a file under the datapack root.
         - `//set` and `//set_mod`, which do nothing.
       - `dist/game/config/AdminCommands.xml` gets the three olympiad
         rows from Java.
       - The olympiad window:
         - It now broadcasts `THE_OLYMPIAD_HAS_BEGUN` and
           `THE_OLYMPIAD_IS_OVER`.
         - It arms the registration-end notice ten minutes before the
           close, cancels the match sweep when it closes, and saves.
         - It records `_compStart` and `_compEnd`.
         - `Scheduler::cancel` stands in for `ScheduledFuture.cancel`.
         - `//endolympiad` cancels the scheduled period end first.
       - Kept quirks:
         - `//diet off` toggles (Java reads a second token).
         - `//tradeoff` cuts the command at 15.
         - `//config_server`, `//olympiad_start` and `//olympiad_stop`
           match on an exact `equals`.
         - `//targetsay` with nothing targeted sends nothing.
         - `//debug` treats any word but `on` as off.
         - `//skill_test` with an unknown id does nothing.
         - `//saveolymp` replies in lower case.
         - `//settruehero` sends no reply.
       - Other fixes:
         - `//setconfig` keeps rates at `float` precision and prints them
           as Java's `Float.toString` does.
         - `//gmliston` and `//gmlistoff` set the GM-list visibility.
         - `//givehero` reads the hero table.
         - `//online` prints Java's ten-line report.
         - `//showdoors` is `AdminDoorControl`'s door drawing; the port's
           text list is gone.
         - The movement debugger keeps Java's anchor rules.
       - The config, olympiad and debug pages are item-0
         `NpcHtmlMessage`s, as in Java.
       - Gaps:
         - `//online` counts players with no connection under `N/A` and
           reports `Max connected: 0` (Java raises it only from its GUI).
         - `//msg` sends no empty parameter slots.
         - The debug drawings are erased at once rather than 1.6–3.1 s
           later.
         - `//skill_test` sends a reuse delay of 0.
         - Ending the competition clears running games instead of
           waiting for them.
     - 2d-6. Done (E13.2d-6, 2026-11-07): `AdminInvul`, `AdminHide` and
       `AdminEffects` follow Java. Essence has no separate `AdminUndying`;
       `AdminInvul` carries both pairs.
       - `AdminInvul`:
         - The four commands match the whole command exactly.
         - The target hears its new state. The GM is told only when it is
           someone else.
         - `//setundying` reaches any creature.
         - An invulnerable target counts as undying, so a toggle makes it
           mortal.
       - `//hide on|off` is `Player.setHiding`: silence, invulnerability
         and invisibility together, with Java's "Currently, …" and usage
         lines.
       - All 36 `AdminEffects` commands go through one `startsWith` chain
         with Java's `menu` tail. The old per-command arms and the
         `_menu` list are gone.
       - Kept quirks:
         - The prefixes overlap. `//para_all_menu` paralyzes the target
           alone, and `//invis_menu x` hides.
         - `//para`, `//bighead` and `//setteam` act only on a target.
         - `//setinvis` toggles any creature.
         - An unknown sky state, an unknown abnormal name (case-sensitive)
           and a bad social id do nothing.
         - `//event_trigger` and `//atmosphere` need every token.
         - The `//ave_abnormal` pager is `ButtonsStyle`, handed
           `pages - 1`, so the last page has no button.
       - The port-only messages are gone from para, bighead, teams and
         targetable.
       - `//play_sound` cuts the command at 17 and sends the type-1
         `PlaySound`.
       - Gaps:
         - Toggled visuals live in the admin list, so a buff's visual is
           not stopped.
         - `//para` does not abort the target's current action.
     - 2d-7. Done (E13.2d-7, 2026-11-07): `AdminTeleport`, `AdminGmSpeed`
       and `AdminSuperHaste` follow Java.
       - All 22 `AdminTeleport` commands go through one if-chain over the
         raw command, in Java's order, with its `substring` cuts.
       - Teleports to a player, `//recall` and `//sendhome` are scattered
         and change instance the way Java's `teleToLocation(loc, true,
         instance)` does. `//sendhome` uses the race's home-town region
         by name.
       - `//recall` wants exactly one argument and refuses a jailed
         player. The recalled player hears "Admin is teleporting you.". An
         unknown name updates the offline row (new
         `DbCommand::SetOfflinePosition`), and the GM gets Java's line for
         the update count.
       - `//teleport` parses floats, and a missing `z` is the geodata height.
         Every miss of the earlier arms answers "Wrong coordinates!".
       - `//show_moves_other` opens `teleports/OtherLocations.htm`.
         `//show_teleport` is the inline Teleport Character page.
       - `//recall_npc` re-creates the NPC at the GM ("Created X on <oid>.").
         A raid keeps its HP and MP; a grand boss or a minion is
         `INVALID_TARGET`.
       - `//gmspeed` uses Java's `Double.toString` in its line.
         `//superhaste` takes an optional time (new
         `apply_skill_effects_timed`), and every parse failure is the
         `sendMessage` usage line.
       - Kept quirks:
         - `//teleport_character <x> <y> <z>` never moves anyone.
         - A bare `//teleto` does nothing.
         - An unknown `//go` direction teleports in place.
       - Gaps:
         - The heading stays the mover's.
         - A recalled NPC has no respawn (this belongs to the spawn audit).
         - The port sends no buff-end system messages anywhere (`S1_HAS_WORN_OFF`,
           `THE_EFFECT_OF_S1_HAS_BEEN_REMOVED`), so `//superhaste 0` is
           silent. This is a skills-wide gap.
       - `admin_recall_char_menu` keeps its old shape until the AdminMenu
         audit.
     - 2d-8a. Done (E13.2d-8a, 2026-11-07): runtime `Spawn` objects and
       `AdminSpawn` against Java.
       - New `world.spawn_table` (`model::spawn_table`,
         `game_loop::npc::spawn_table`) ports Java's `Spawn`:
         - The fields are amount, respawn window, instance, `_doRespawn`,
           the spawned NPCs and the scheduled count.
         - `init` arms respawn only for a positive delay.
         - Every NPC leaving the world, by decay or delete, runs
           `decreaseCount` from `despawn_npc`. While respawn is on, that
           schedules `ScheduledTask::RuntimeSpawnRespawn`.
       - `SpawnData.addNewSpawn` writes `data/spawns/Others/<tileX>_<tileY>.xml`
         as Java does: a new file, or the line added before `</group>`. The
         directory is set only by the game loop, so test worlds never write.
       - All 22 `AdminSpawn` commands go through one if-chain over the raw
         command:
         - The spawn commands are permanent outside an instance, and
           `//spawn_once` is not. `//spawnat` always writes the file.
         - The name search takes the longest run of matching words.
         - New `//circlespawn` and `//spawn_misc`.
         - `//list_spawns` covers static and runtime spawns, with Java's
           `Spawn.toString()` lines and scattered teleports.
         - `//topspawncount` and `//spawn_debug_print` print as Java does;
           `//spawn_debug_print` goes to the server log.
         - `//unspawnall` and `//respawnall` send the SM 1278 broadcast,
           delete the DB bosses' rows, stop and drop spawns, reload the
           scripts and tell the GMs.
       - `//recall_npc` re-creates the NPC as a permanent spawn with the old
         respawn delay.
       - Dropped:
         - The quick-box target fallback (`quick_box_npc_id`,
           `resolve_npc_id`). Java has none.
         - The port-only `//spawnnight` and `//spawnday`, which have no
           handler in Java.
       - Kept quirks:
         - An unknown npc opens `spawns.htm` with fake players off and
           answers `YOUR_TARGET_CANNOT_BE_FOUND` with them on.
         - A count of 0 registers the spawn and answers
           `YOUR_TARGET_CANNOT_BE_FOUND`.
         - `//spawn_reload` does not re-read files.
         - An NPC waiting on its respawn timer survives `//unspawnall`.
       - Gap: a respawned runtime NPC gets a fresh object id, where Java
         reuses the `Npc`.
     - 2d-8b. Done (E13.2d-8b, 2026-11-07): `AdminDelete`, `AdminScan`
       and `AdminSummon` follow Java.
       - `SpawnData.deleteSpawn` is `spawn_table::delete_spawn`: the text
         rewrite of the spawn's file (the template's own, or
         `Others/<tile>.xml`), by id and point, or by territory name to
         `</group>`. A file left under 8 lines is deleted. Database bosses
         go through `DatabaseSpawnManager.deleteSpawn` instead.
       - Static spawn-line NPCs carry `SpawnLineNpc`, so `Npc::spawn_ref`
         is trusted only for them. `SpawnTable.spawns_dir` (`data/spawns`)
         replaces `xml_dir`. `Territory` keeps its `name`.
       - `//delete [range]`, `//delete_group` (the whole group),
         `//deleteNpcByObjectId` (Java's lines, a plain message, no list
         re-render), `//scan` (regex params, bare pager bypass, id-only
         Delete links), `//summon` and `//summon2` (dispatched through
         `//create_item` and `//spawn_once` with the confirm flag).
       - Kept quirks: `//delete` on a territory spawn re-dispatches
         `//delete_group` through its confirm dialog on the GM's target;
         deleting one of two `Others` spawns removes the file; the
         temporary-spawn line has two spaces and is sent before the id and
         count are checked.
     - 2d-9. Done (E13.2d-9, 2026-11-07): `AdminCreateItem` and
       `AdminDestroyItems` follow Java (`AdminEnchant` was already Java's).
       - `AdminCreateItem` is one chain over the raw command:
         `//itemcreate`, `//create_item <id> <count> [enchant]` (three
         tokens read, the rest ignored), `//create_coin` (`Adena`,
         `AncientAdena`, `LCoin`, case-sensitive), `//give_item_target`
         ("Invalid target." first), `//give_item_to_all` (every other
         player, "N players rewarded with X"), `//delete_item` and the new
         `//use_item` (equip toggle or item handler on the owner's behalf,
         then the owner's item list).
       - `AdminDestroyItems` sends one `InventoryUpdate` and no message;
         worn gear goes only for the `all` forms.
       - Dropped: the port-only `//delete_quest_item`, and the port's own
         lines ("Gave item …", "Destroyed N item(s).", "Unknown coin
         name.").
       - Kept quirks: the enchant form's "not enchantable" line also for an
         enchant of 0; `//give_item_to_all` and `//delete_item` send their
         owner no `InventoryUpdate`; a parse error in `//give_item_to_all`,
         `//delete_item` or `//use_item` answers nothing; `//delete_item` on
         protected loot answers "Item deleted." and deletes nothing.
       - Gap: a negative `//delete_item` count is clamped instead of growing
         the stack.
     - 2d-10a. Done (E13.2d-10a, 2026-11-07): all 20 `AdminSkill`
       commands follow Java, as one chain over the raw command.
       - New: the skill browser (`//skill_list`, `//skill_race`,
         `//skill_class`, `//skill_add_list`) over `PlayerClass` and the
         complete class trees, with `Race::name`, `class_names::all_classes`
         and Java's `DefaultPageHandler`.
       - `//get_skills` and `//reset_skills` swap through one server-wide
         saved set (`World.admin_saved_skills`, Java's `static`).
         `//remove_all_skills` stops the effects and sends no page.
         `//add_clan_skill` moved here from the pledge commands, with
         Java's range check and its doubled clan-skill message.
         `//cast` casts; `//castnow` resolves a forced target and activates
         the skill on each affected creature.
       - `give_clan_skills` is Java's grant and counts the skills granted;
         the port's residence self-heal and re-apply pass are gone.
       - `default_pager` takes Java's `pages - 1` and uses
         `L2UI_CT1.Button_DF_Down` for its back image.
       - Kept quirks: the throwing arms answer nothing; `INVALID_TARGET`
         twice from `//add_skill` and `//add_clan_skill`;
         `//remove_skill` refreshes the GM's skill list; every class-page
         row is dark.
       - Port choices: class pages by id, a skill with no level 1 skipped;
         `//setskill` stores the skill; `//give_all_skills` skips the
         tree's `removeSkill` entries.
     - 2d-10b. Done (E13.2d-10b, 2026-11-07): all 11 `AdminBuffs`
       commands follow Java, as one chain in the new `admin/buffs.rs`
       (`//viewblockedeffects` and `//switch_gm_buffs` moved out of
       `gm_util`).
       - The `getbuff_skills.htm` and `getbuff_effects.htm` windows, seven
         rows a page, with Java's row markup and pager links by object id.
         `//stopbuff`, `//stopallbuffs` and `//viewblockedeffects` take an
         object id; `//getbuffs` takes a name or an object id.
       - `//stopallbuffs` and `//areacancel` are `stopAllEffects` (the
         irreplaceable-buff filter of `dispel_all`). `//switch_gm_buffs`
         swaps the GM kits when exactly one is configured.
       - Messages, `THAT_IS_AN_INCORRECT_TARGET` and the caught exception
         text (`null` / `For input string`) are Java's.
       - Port choices: buff order, then passives by id; passives are the
         known passive skills plus passive entries; `//viewskilleffects`
         names effects by port variant, so stat effects read `StatModifier`.
     - 2d-11. Done (E13.2d-11, 2026-11-07): `AdminHeal`, `AdminKill`,
       `AdminRes` and all 10 `AdminMenu` commands follow Java.
       - `AdminMenu` is one chain in the new `admin/char_menu.rs`. The name
         buttons take the rest of the command and never fall back to the
         GM's target (the quick-box convention is gone);
         `//teleport_character_to_menu` teleports instead of opening
         `teleports.htm`; the recall forms scatter, reopen the panel per
         member and use Java's lines; `//kill_menu` opens `charmanage.htm`
         or `main_menu.htm` and strips no effects.
       - `//res` revives through `doRevive` with `restoreExp(100)`, to the
         configured respawn share, and an NPC selection is revived too.
         `//kill` and `//kill_monster` are one command; the kill strips
         effects through `dispel_all`.
       - The handler's uncaught-exception line is one helper
         (`handler_exception`, a plain message), with Java's
         `NullPointerException` / `NumberFormatException` /
         `ArrayIndexOutOfBoundsException` text. `restore_exp` is split out
         of `do_revive_with`.
       - Dedup: the three admin `java_split` copies and `spawn`'s
         `is_numeric` are gone in favour of `commons::util`.
     - 2d-12. Done (E13.2d-12, 2026-11-07): an exception that leaves a
       Java handler is `AdminCommandHandler`'s `Exception during execution
       of  '…'` line, not silence. The audited handlers that claimed
       otherwise now send it, with Java's exception text:
       - `AdminSkill`: a bad number in `//remove_skills`, `//setskill`,
         `//skill_class` and `//skill_add_list`, a missing `//setskill`
         argument, an unknown race or class (`No enum constant …`, the
         class resolved before the page), and a negative remove page
         (`ArrayIndexOutOfBoundsException` on its first row, with Java's
         `int` wrap). This corrects the 2d-10a quirk note.
       - `AdminCreateItem`: `//delete_item` and `//use_item` past the end
         (`begin n, end m, length m`), their bad numbers and
         `//give_item_to_all`'s, and a missing item (`NullPointerException`)
         or another kind of object (`ClassCastException`, by the object's
         Java class).
       - `//targetsay` with nothing selected, `//shutdown`/`//restart` past
         `int`, `//msgx` past `int`, and `//teleport_character <x> <y> <z>`
         (a bad coordinate, or the `null` GM's `NullPointerException`; a
         missing one is caught).
       - `//pledge setlevel`'s abort carries Java's line, and
         `Reject::Abort` is reported as a plain message.
       - `AdminTarget`, `AdminTargetSay` (otherwise) and `AdminRepairChar`
         were already Java's.
     - 2d-13. Done (E13.2d-13, 2026-11-07): `AdminRide` and
       `AdminTransform` are one Java if-chain each, over the raw command.
       - The wyvern is Essence's 15955 everywhere (`//ride_wyvern`, the
         wyvern manager, the tests), and the mount type comes from the
         categories (`MountType.findByNpcId`).
       - `//ride_horse` is transform 106, which Essence lacks, so it fails
         silently; a transformed subject gets SM 2058. "Transform data
         missing." is gone.
       - `//unride` is Java's: untransform a horse, then untransform a bike
         or else dismount, so an unmounted `//unride` runs the full
         dismount (gauge, `Ride`, UserInfo). `mounts::dismount` keeps the
         usual mounted guard for every other caller, over the unguarded
         Java body.
       - `Player.dismount()` gains its `!isGM()` sky exemption, the
         `NoLandingZone` elevation skip and the `ActionFailed` after each
         refusal.
       - `transforms::transform` is `Creature.transform` with its gates (a
         flying form east of `GRACIA_MAX_X`, a riding form in a siege), for
         the admin rides, `//transform` and cursed weapons.
       - `//transform` needs a selected player. A bare `//transform` on a
         transformed target untransforms. "Unknown transformation ID" goes
         to the target, and an id past `int` is the handler's NFE line.
         `//transform_menu <x>` is a `//transform`. The SM names are
         Essence's (`…RIDING_A_GUARDIAN`, `…WHILE_IN_THE_WATER`).
       - `//untransform` is `stopTransformation(true)`, on the target or the
         GM, with `INVALID_TARGET` for anyone not transformed.
       - The wyvern manager sends SM 1249 to a non-strider rider.
       - `AdminVitality` is Java's apart from the GitHub #8 feedback lines,
         which stay pending the final report.
       - Left for their own audits: the `Transformation` effect still calls
         `apply_transform_state` without the `transform` gates, Rabbits
         still uses transform 105 (absent on Essence), and `DispelBySlot`
         skips Java's `hasAbnormalType` guard. The `pet_data` dist tests
         still name Interlude pets.
     - 2d-14. Done (E13.2d-14, 2026-11-07): `AdminAnnouncements`,
       `AdminChangeAccessLevel` and `AdminClan` against Java.
       - `//announces` speaks through `sendSysMessage`. A number past
         `int` (every subcommand and `list`'s page) and an edit of an
         event line (`UnsupportedOperationException`) are the handler's
         exception line, not silence.
       - `//changelvl <name> <level>` with a bad level is the handler's
         NFE line.
       - `AdminClan` is one switch in `admin/clan.rs`. The subject is an
         object id, a name or the selection, each with Java's SM. Clan
         info fills the castle, clan hall, fortress (`OrcFortess`),
         reputation and ally. `//clan_changeleader` is silent to the GM
         and refuses an academy member to their face. Pending rows name
         the nominee from the name table.
       - `clans::set_new_leader` is `Clan.setNewLeader`. It has no
         same-leader early return. It dismounts a flying ex-leader, moves
         the siege skills and the privileges (stored for both, online or
         not), clears the stored nominee, broadcasts the clan status and
         tells the clan. It replaces `force_new_leader` for the daily
         reset too.
       - Left for the siege audit: the port's leader siege skills are
         19034/19035/247 (+844/845), while Essence's
         `SkillData.getSiegeSkills` is 246 Seal of Ruler, 247, 326 for a
         noble, and 844/845.
     - 2d-15. Done (E13.2d-15, 2026-11-07): `AdminClanHall`, `AdminDebug`
       and `AdminDisconnect` against Java.
       - `//clanhall` is Java's `page=`/`id=`/`action=`/`actionVal=`
         reader (`admin/clan_hall.rs`, sharing `spawn`'s `scan_param`).
         It shows `clanhall_list.htm` (four a page) and
         `clanhall_detail.htm` (grade, size, owner and functions with
         Remove buttons), and every action lands back on the page:
         doors, teleport inside/outside/here, give, take and cancelFunc.
       - Kept: `give` frees the hall for a clanless target after its
         refusal, an unknown hall answers twice before the list, and
         `cancelFunc`'s bad value is the handler's NFE line.
       - `//debug`'s switch-off erases on Java's delayed one-shot (3.1 s
         doors, 1.6 s geodata and movement; `ScheduledTask::DebugErase`),
         and a missing `debug.htm` is the handler's NPE line.
       - `AdminDisconnect` was already Java's.
     - 2d-16. Done (E13.2d-16, 2026-11-07): `AdminDoorControl`,
       `AdminEnchant` and `AdminFakePlayers` against Java.
       - `AdminDoorControl` is one chain (`admin_door_control`), and
         `//showdoors` goes through it. The id is the command past its
         11th (12th) character, and Java's logging `catch` makes a bad,
         doubled-space or trailing id silent. `//openall`/`//closeall`
         say nothing, and only the exact commands act.
       - `//fakechat` reads the command past its 15th character, split on
         single spaces, so an empty word stays in the text. A bare
         command is the handler's SIOOBE line, and every line is
         `sendSysMessage`.
       - `AdminEnchant` was already Java's. The page loop's carried
         `currentEnch` cannot show: a slot's template and item are
         present together.
     - 2d-17. Done (E13.2d-17, 2026-11-07): `AdminFence`, `AdminGeodata`
       and `AdminGm` against Java.
       - Fences are ported whole. `FenceData.xml` spawns at boot
         (`space/fences.rs`), each fence draws with
         `ExColosseumFenceInfo` (plus one copy per height), and the
         visibility deltas carry it in and out (only the base drawing is
         forgotten, Java's quirk). A closed state blocks `canSeeTarget`,
         `getValidLocation` and `canMoveToTarget` through the geo
         `FenceGrid` (Java's `checkIfFenceBetween`, its either-coordinate
         `crossLinePart` and start-z test kept).
       - The port's geo queries carry no instance, so a fence placed
         inside an instance never blocks.
       - `//addfence`, `//setfencestate` ("mustr"), `//removefence`
         (always back on page 0), `//listfence` (NFE on a bad page) and
         `//gofence` (any object) as Java has them. `skills::page_of`
         now takes the page size; the `buttons_pager` copy is gone.
       - `AdminGeodata` is one chain (`geo_editor::admin_geodata`).
         `//geo_spawn_pos` reports `getHeight` and `//geo_can_move` is a
         sight test with "Can (not) move beeline", both as in Java.
         `//geo_can_see` refuses with `CANNOT_SEE_TARGET` and uses the
         object check (door or artefact always seen, same instance).
         `//dn`'s `getGeoY(getX())` default is kept, the long-form edits
         are silent, one number is geoX, `//ge` throws
         NoSuchElement/NFE/NPE like Java, and `//geosaveall` sweeps
         Java's shifted tile range.
       - `//geomap_reload` is new: the engine reads the tile again into
         a gated overlay and drops that tile's edits.
       - `AdminGm` was already Java's; `deleteGm` has nothing to do,
         because the port derives its GM list from the access level.
       - One `handler_nfe` in `admin/mod.rs` replaces the per-module
         copies.
     - 2d-18. Done (E13.2d-18, 2026-11-07): `AdminGmChat`, `AdminHtml`
       and `AdminHwid` against Java.
       - `//gmchat`, `//gmchat_menu`, `//snoop`, `//html` and
         `//loadhtml` were already Java's: the 13/18/12-character
         offsets, the menu page after any `gmchat_menu`, the fallback to
         the target, "My text is missing" and the uncached reload.
       - `//hwid` builds its page with `setHtml(getHtm(…))`, so a missing
         `charhwinfo.htm` is now the handler's `NullPointerException`
         line, not the "text is missing" page.
     - 2d-19. Done (E13.2d-19, 2026-11-07): `AdminInstanceZone`,
       `AdminKick` and `AdminLogin` against Java.
       - `AdminLogin` is one chain (`world_cmds::admin_login`) with
         Java's lines. The gm-only, all and login commands act only as
         the exact command. Max players echoes the number as typed, and
         list type tries a number, then the named types
         (`config::server::server_type_id`, now shared with the ini
         parse).
       - Kept: list age compares against `ServerListAge` but stores
         into `ServerListType`, and sends the typed age unmapped.
       - The gm-only flag, server type and max players also reach the
         login link (`LoginLinkCommand::Reconfigure`), so a reconnect
         registers with the live values, as Java's statics do.
       - `//instancezone_clear` reports Java's exception messages (null,
         the NFE's, the offline player's `getName()` NPE) and names the
         player as found. `//instancezone` on a non-player target shows
         nothing.
       - `AdminKick` was already Java's.
     - 2d-20. Done (E13.2d-20, 2026-11-08): `AdminManor`,
       `AdminMessages` and `AdminPathNode` against Java.
       - `//path_find` acts only as the exact command (`equals`), so
         trailing text does nothing.
       - `AdminManor` and `AdminMessages` were already Java's (the
         `startsWith("admin_msg ")` gate, `//msgx`'s whole-command quote
         walk and its "Exception: " lines). The one kept deviation is
         `//msg`, which sends the message without Java's empty
         parameter block.
     - 2d-21. Done (E13.2d-21, 2026-11-08): `AdminPcCafePoints`,
       `AdminPetition` and `AdminPrimePoints` against Java.
       - The points commands use Java's `int` arithmetic: an `increase`
         that goes negative lands on the maximum, sums wrap, and a
         `decrease` floors at zero. `rewardOnline` caps at
         `Integer.MAX_VALUE`, skips players already there, and counts
         only players with a connection. Its range form is
         `getVisibleObjectsInRange` (3×3 regions, same instance, 3D, no
         GM). `//primepoints set` reports the typed value.
       - Both menus are `setHtml(getHtm(...))`, so a missing page is the
         NPE (`menu::send_admin_htm`, now shared with `//hwid`).
       - `AdminPetition` is one `admin_petition` with Java's id parse
         (-1 when missing), its `equals`/`startsWith` order and its
         SystemMessages: in consultation 390, in process 407, accept
         refused 388, reject refused 393, then the list.
       - `//view_petition` fills `petition.htm`. The pending list is
         Java's table (Main/Back, row colours, submit time, online
         colours, the doubled type, "There is more pending petition..."
         after 11 rows).
       - Kept: `//force_peti` takes `substring(15)`, keeping the
         command's last `i`. It has no already-pending check and submits
         as OTHER.
       - `submitPetition` is shared with `RequestPetition` and broadcasts
         as the petitioner, before the petitioner's receipts, as Java
         does.
       - Deviations: the pending list goes in id order, not `HashMap`
         order. Petition ids come from a private counter, not
         `IdManager`.
     - 2d-22. Done (E13.2d-22, 2026-11-08): `AdminQuest` and
       `AdminServerInfo` against Java.
       - `AdminQuest` is one `admin_quest` (`admin/quest_scripts.rs`)
         over all six commands, in Java's `startsWith` order.
       - Unload cancels the script's quest timers and timer-executor
         holders, then rebuilds the registry without it. Reload and
         `//script_load` register it again, last, and rerun `onLoad` and
         the grand-boss read, as a re-executed constructor does.
       - `findScript` takes an all-digit name as a quest id; overflow is
         the NFE.
       - `//script_dir` lists `data/scripts` as `showDir` does: shortened
         quest names, the `..` link, "Wrong path.", the 17200 cut.
       - `//quest_info` has Java's rows and its running counter. It needs
         the trailing space, so the bare command does nothing.
       - `//show_quests` covers every NPC-type hook. A player target lists
         the player-wide scripts.
       - Kept: `//script_unload` with no name prints the `//script_load`
         usage. The item count is followed by ":" with no space.
       - Deviations: event types are listed in `EventType` order. There
         is no Timers block. A script file with no compiled script behind
         it fails to load.
       - `//serverinfo` is `new NpcHtmlMessage()` (item 0) with
         `setHtml(getHtm)`, so a missing page is the NPE.
         `menu::send_admin_htm` now takes the item id, and
         `menu::send_admin_file` is the `setFile` form.
     - 2d-23. Done (E13.2d-23, 2026-11-08): `AdminReload`'s command
       and data tables against Java (`admin/reload.rs`).
       - All 98 types and the `reload_menu` / `reload_menu_page` pager are
         ported: 16 buttons a page, Prev/Next, the value box, the NPE on a
         missing `reload.htm`, the NFE on a bad page.
       - Each type re-reads its data the way boot does. Then "<gm>:
         Reloaded …." goes to every GM, and the WARNING line follows. An
         unknown type is only the usage line.
       - Kept: `item` also re-reads the HP bonus, `skill` the skill trees.
         `npc` rebuilds the AI skill buckets. `quest` reloads by name, by
         id (NFE on overflow) or, with no value, every script.
       - The datasets with no port loader (appearance, beautyshop,
         characterstyles, combination, crystalizable, dynamicexprate,
         elementalattribute, equipmentupgrade, petskill, primeshop,
         raiddropannounce, secondaryauth, shuttle) and the compiled
         master handlers only answer.
       - The world-side types (castle, clanhall, crest, cw, door, fence,
         instance, spawn, staticobject, walker, zone) re-read their tables
         only for now.
     - 2d-24. Done (E13.2d-24, 2026-11-08): `AdminReload`'s world-side
       types.
       - `fence` removes every fence, including `//addfence` ones (Java's
         `FenceData` holds both), and spawns the datapack's again.
       - `crest`, `cw` and `instance` re-run their boot loads through new
         DbCommands (`ReloadCrests`, `ReloadCursedWeapons`,
         `ReloadInstanceTimes`). The re-entry times are cleared first, as
         `_playerTimes.clear()` does. Crests go through one
         `install_crests`, shared with `ClansLoaded`.
       - Deviations: `door`, `staticobject`, `clanhall` and `zone` re-read
         data only. Java spawns duplicate doors and static objects,
         replaces the clan hall objects, and rebuilds the zones. `spawn`
         replaces templates where Java appends a copy.
       - Boot gaps found on the way: `CrestTable.load`'s cleanup of
         unused crests and `CursedWeaponsManager.controlPlayers` aren't
         ported, at boot or on reload. They belong with those managers'
         audits.
     - 2d-25. Done (E13.2d-25, 2026-11-08): `AdminShop`, `AdminShowQuests`
       and `AdminShutdown`.
       - `//buy` parses `substring(10)`. A bad id is looked up as -1, and a
         missing list only sends `ActionFailed`. The window is three
         `ExBuySellList`s: buy, sell and the castle tax tab (type 3, Giran,
         Goddard, Aden). The merchant's `showBuyWindow` now sends the tax
         tab as well. `//gmshop` is `equals`. `//multisell` and
         `//exc_multisell` are new.
       - `separateAndSend`'s gate is Essence's. `isNpcAllowed` is false
         for a list with no `<npcs>`, and there is no `isNpcOnly`. A GM
         opening a restricted list gets Java's notice and the list.
       - `//charquestmenu` and `//setcharquest` are one handler, rebuilt on
         Java's `split(" ")`, its target rules and its sequential mode
         `if`s. `CREATE` takes a quest number. `COMPLETED` throws without
         its fifth word. `CC` is unreachable, as in Java. Every edit ends
         with an empty `sendMessage` and the quest's editor. The lists
         read the live quest states, the ones a flush would write.
       - The shutdown form uses `setFile`'s missing-page text.
       - Gap for the commerce audit: `MultiSellChoose` doesn't re-check
         the list's NPC, object id, instance and distance, or apply the GM
         exception.
     - 2d-26. Done (E13.2d-26, 2026-11-08): `MapRegionData` and
       `getTeleToLocation`, ahead of `AdminZone`, which prints them.
       - The regions carry Java's town name and all four respawn lists
         (ordinary, other, chaotic, banish) and the `<banned>` redirects.
         The getters are Java's: `getNearestTownRespawn`,
         `getNearestKarmaRespawn` (with the flying fallback region),
         `getRestartRegion*`, `getMapRegionLocId`, `getClosestTownName`,
         `getSpawnLocByRegionName` and `getMapRegionTown`. Every respawn
         list is picked at random under `RandomRespawnInTownEnabled`, else
         its first point.
       - `game_loop::space::map_region::tele_to_location` is
         `getTeleToLocation`: clan hall, castle (owned, or defended here),
         siege flag, then the timed zone exit, karma respawn, a siege
         participant's castle "other" point, instance exit, faction base
         and the town. `teleport_to_town` is `teleToLocation(TOWN)`, with
         the random offset.
       - `RequestRestartPoint.portPlayer` is Java's: jail forcing type 27,
         no move for a type the player can't use, types 6 and 7 inert, the
         paid resurrection carried into type 25, and the random offset.
         Escape is `teleToLocation(type, null)` plus the Training Zone
         entrance. `/loc`, shout and trade chat, and the castle gatekeeper
         shout use `getMapRegionLocId`.
       - Gaps found on the way: `RequestRestartPoint` type 5 (GM and
         feather revive) isn't ported. The instance exit model knows only
         `FIXED` and `ORIGIN`, not `RANDOM`, `TOWN` or `NONE`. Both are for
         the instance and death audits.
     - 2d-27. Done (E13.2d-27, 2026-11-08): `AdminZone`, in its own
       `admin/zone.rs`.
       - `//zone_check` sends `zone.htm` (the 17 flags and the zone list
         with ids under 300000), then the map region, geo region, closest
         town and the four `getTeleToLocation` lines outside an instance.
         A missing page, or a target with nowhere to go, is Java's
         exception.
       - `//zone_visual` drops its markers at Z + 5. No argument, a bad
         id and an unknown id are Java's three exceptions, and only `all`
         reopens the page. `//zone_visual_clear` reopens it too. The port's
         own replies are gone, and so is `//zones`, which no Java handler
         has.
       - Deviations: zones without an XML id are 0 here (Java numbers
         them from 300001), so `//zone_visual <id>` can't reach them. The
         page's flags read the port's zone predicates.
       - Gaps for the zone audit: `isInsideZone(NO_STORE)` misses
         `PeaceZone` and `JailZone`, and `NO_SUMMON_FRIEND` misses
         `JailZone`, `SiegeZone` and `ResidenceTeleportZone`. `DANGER_AREA`
         is every `EffectZone` here, where Java needs `showDangerIcon`.
     - 2d-28. Done (E13.2d-28, 2026-11-08): the `world_cmds` and
       `AdminInstance` re-audits.
       - `world_cmds`: `//open <id>`/`//close <id>` and `//openall`/
         `//closeall` reach only the world's doors (`DoorData`), never an
         instance's copies. The rest already matched Java.
       - `AdminInstance` is one handler on the lower-cased command word.
         `//instancelist` is always the list, four a page with Java's strip,
         and its `id=` buttons redraw it. Create, teleport and destroy are
         silent on a bad id. Create draws the enter location once and moves
         the enter group (a command channel's members, else the party, else
         the GM) only when there is one. The detail page shows the template's
         eject time, `removeBuffs` and the empty time through `toMinutes`.
       - Instance templates take Java's rules: a positive duration only, the
         `InstanceNames.xml` name when the XML has none, the first of a
         repeated id, `<time eject>` over `EjectDeadPlayerTime` (Valakas'
         Temple's 5), and `<removeBuffs type="ALL"/>` stripping the player,
         servitors and pet on entry (Dwelling of Spirits, Leona's Dungeon).
         A player on an event is never armed for the eject.
       - One `NextPrevPageHandler` (`admin::spawn::next_prev_pager`), now
         Java's (`<<`/`<`/`>`/`>>`, the `pages + 1` total), replacing
         editchar's copy and the port's relabelled one. The clan hall,
         announcement and instance lists floor and clamp the page as
         `PageBuilder` does. `unique_gacha`'s HashMap-order copy is gone, in
         favour of `pet_data::java_hash_insertion_order`.
       - Gaps: `WHITELIST`/`BLACKLIST` buff removal needs `isIrreplaceableBuff`,
         which the skill table folds into `stay_after_death` (no Essence
         instance uses them). A second death re-arms the eject without
         cancelling the first task.
     - 2d-29. Done (E13.2d-29, 2026-11-08): `AdminPledge`, rewritten on
       Essence's handler.
       - The target is the targeted player, else the GM. No action is "Not
         allowed Action on Clan"; every action but `create` needs a clan
         leader (`S1_IS_NOT_A_CLAN_LEADER`). `create` asks for a name.
         `info <name>` shows any clan by name, and an unknown name sends
         nothing. `setlevel` and `rep` answer a missing or bad number with
         "Level/Points incorrect." and the usage line. New `arena <stage>`
         sets the clan's Monster Arena stage (`MA_C<clanId>`). An unknown
         action is "Clan action not allowed.".
       - Java's panel exits are kept: the successes of `create`, `dismiss`,
         `info` and `setlevel` leave it closed, the failures and `rep`
         reopen it, and `arena` falls through into "Clan command not
         allowed." and the panel.
       - `guard`'s `SmWith`, `Msg` and `Abort` rejections, used only by the
         old body, are gone.
     - 2d-30. Done (E13.2d-30, 2026-11-08): `AdminPremium` on Essence's
       handler.
       - The name is the command past its word and one character, so a bare
         command is "Please enter a valid account name." (or, kept from
         GitHub #5, the target's key) and every command ends on the menu,
         which `//premium_menu` therefore sends twice. The replies are
         `sendMessage`s, worded "Account " or "Player " by the new
         `AccountWidePremium`, which also picks the store's key (account or
         character name). The PC-cafe re-arm runs only under
         `PcCafeRetailLike`, on the first player whose account `matches` the
         typed name as a regular expression.
       - Deviation: the status is read live from the store; Java caches it
         on the `Player` at login with an expire task, and `addPremiumTime`
         flags only the first online character of the account.
     - 2d-31. Done (E13.2d-31, 2026-11-08): the `AdminCastle` re-audit.
       - `showRegWindow` is `listRegisterClan` alone: the `SiegeInfo` window,
         without the port's roster line.
       - `addAttacker`/`addDeffender` are `register…(target, force)`: the
         refusals ("owned by NPC", already requested) go to the target,
         and Java's `saveSiegeClan` (now `siege::save_siege_clan`, shared
         with `register`) skips a castle-owning clan or a full side
         silently. `removeAttacker`/`removeDeffender` are
         `removeSiegeClan(Clan)`: nothing for the castle's own owner.
       - Java's throws: an id past `int` is the `NumberFormatException`
         line, and a side word `CastleSide` lacks is `Enum.valueOf`'s
         `IllegalArgumentException`, with no castle page.
       - Gaps for the siege audit: `saveSiegeClan`'s mercenary reset (no
         player mercenaries here), Gludio's level 3–4 rule, and the port's
         extra "registration over" step in `checkIfCanRegister`.
     - 2d-32. Done (E13.2d-32, 2026-11-08): the `AdminCursedWeapons`
       re-audit.
       - A missing name is the caught exception's usage line and then
         "Unknown cursed weapon ID."; an unknown one is the second line
         alone. `//cw_add` and `//cw_remove` no longer redraw the panel,
         which Java leaves alone.
       - `//cw_add` is Java's `addItem` → `CursedWeaponsManager.activate` →
         `setEndTime` + `reActivate`: a wielder given a second weapon gets
         the "cannot own two" branch (a full stage on the held one, the new
         one erased), and `reActivate` then flags the erased weapon active
         with no wielder until its clock runs out. The new end time is
         saved only by the shutdown save.
       - `endOfLife` is Java's whole method: besides the wielder (online or
         offline), it destroys the weapon from the bag it sits in and
         decays it from the ground, so `//cw_remove` on a drop now takes it
         away; the pickup's "cannot own two" branch announces the
         disappearance and drops the row, as Java's `endOfLife` does there.
       - `admin::cursed_weapons` no longer re-exports `now_millis`.
       - Gap: `CursedWeapon.activate`'s mounted branch isn't ported.
     - 2d-33. Done (E13.2d-33, 2026-11-08): the `AdminPForge` re-audit.
       Dispatch is on the raw command (`equals("admin_forge")`, and the other
       two only with the trailing space, so a bare `//forge_values` is a
       no-op and one with only the space shows usage without "Invalid op
       codes!"). `sc`/`sb` collect parts and decode at write time with
       `Integer.decode` and then truncate, so a bad operand sends nothing yet
       shows the values page with no message. `cs` writes with
       `Byte`/`Short.decode` into a 32767-byte buffer and then always throws
       into the usage, with "Not enough values!" first only when the tokens
       run out; the port's invented `cs` message is gone. A null format adds
       nothing to the bypass. The `;` split drops trailing empties. `$tboid`
       stays literal without a playable target, the target coordinates give
       0 without a target, and `$ttitle` reads an NPC's title. The
       `Long.decode` family now rejects a sign after the prefix, and
       `Double.parseDouble` takes Java's spellings and suffixes. The local
       `name_of` copy gave way to `maybe_object_name`. Gaps: a hex-float
       `f` operand and a `BigInteger` wider than i128 are refused, and the
       current boat is untracked, so `$boid` is 0.
     - 2d-34. Done (E13.2d-34, 2026-11-08): the `AdminGrandBoss` re-audit.
       A boss with no `grandboss_data` row NPEs on
       `getStatSet(id).getLong("respawn_time")` (formatted before the status
       check), so no page is shown even for an alive boss. The nest lookup is
       `getZoneById(id, NoRestartZone.class)`, so a missing zone or one of
       another type reads "Zone not found!" instead of 0. The exception lines
       carry the command as typed and Java's helpful-NPE text for the null
       `antharasAi()`/`baiumAi()`. The inline zone test gave way to
       `helpers::in_zone`, and the glob import is gone. Gap: the respawn time
       is formatted in UTC, as everywhere in the port (Java uses
       `ZoneId.systemDefault()`).
     - 2d-35. Done (E13.2d-35, 2026-11-08): the `AdminPcCafePoints` /
       `AdminPrimePoints` re-audit. Both `getTarget`s are
       `target.asPlayer()`, so a targeted servitor or pet now means its
       owner, not the GM. Both check `actualCommand.equals(...)`
       case-sensitively, so a mixed-case command routed in by the
       case-insensitive lookup does nothing. The rest already matched. The
       now-unused `admin::target_player` is gone. Gap: an `EffectPoint`/
       `Decoy` target also answers `asPlayer()` with its owner in Java, but
       the port's `SummonerRef` also marks script-summoned NPCs (null in
       Java), so those targets fall back to the GM.
     - 2d-36. Done (E13.2d-36, 2026-11-08): the `AdminEvents` re-audit.
       `contains("_menu")` and the arm `startsWith`s run on the whole line,
       so a name carrying `_menu` shows the menu too. A name that finds a
       non-`Event` script fails the `(Event)` cast into the arm's usage
       line; the stop arm's line reads `//event_start`, Java's copy-paste,
       kept. Gap: the menu lists events in registry order, while Java walks
       `ScriptManager._scripts` (a `ConcurrentHashMap` over every loaded
       script), whose order depends on the full script count.
     - 2d-37. Done (E13.2d-37, 2026-11-08): the `AdminMissingHtmls`
       re-audit, the last of the existing handlers. Java's test has five
       clauses. Only a type keeping `Npc.getHtmlPath` can land on
       `npcdefault.htm`; `Fisherman`, `Warehouse` and `Guard` are checked in
       their own directories. Every other `Merchant`, including
       `Teleporter`, `PetManager`, `FortManager` and `FortLogistics`, is
       judged by `merchant/<id>.htm`, Java's quirk, kept. The village
       masters, `FriendlyNpc` and `SchemeBuffer` are never reported (the port
       had read each type's own directory). `//next_missing_html` takes the
       first offender in `_allObjects` order (a `ConcurrentHashMap` bucket
       order sized by the object count) instead of the lowest npc id.
       `EntityStore::len` was added for it. Gap: Java's map also holds
       inventory items, which are not world objects here, so the table size,
       and with it the pick, can differ on a populated server.
     - 2d-38. Done (E13.2d-38, 2026-11-08): `AdminAdenLab`, new. The
       plain commands match the whole line with `equalsIgnoreCase`, so
       anything after the name does nothing, and `//adenlab` is Java's
       empty `TODO`. `//adenlab_reload` loads the data whatever
       `AdenLabEnabled` says (Java's `reload()` is an ungated `load()`), and
       `//reload adenlab` now does the same. `//adenlab_reset` needs a player
       target. It resets every boss (page 1, no cards, both option maps
       cleared, transcend 0), removes each boss's stage skills
       (`removeSkill`, stored, effects cancelled), sends its
       `ExAdenLabBossInfo`, recalculates the combat power, re-applies item
       skills, recalculates stats, and kicks the player as an illegal action.
       `//adenlab_setmax <boss>` wants exactly two single-space parts, with
       `Byte.parseByte` errors on the handler line. It sets page 25 and
       transcend 3, and merges Java's fixed boss-1 option string whatever
       boss is named (kept), or refuses as "already maxed out". The
       manager's `remove_skill`/`apply_item_skills` and the reload's
       `broadcast_message_to_gms` were widened for it. Gap: the reset's
       `DELETE FROM aden_laboratory` is left to the kick's save, which writes
       the reset rows over it, so a row for a boss no longer in the data
       stays.
     - 2d-39. Done (E13.2d-39, 2026-11-08): `AdminAugment`, new.
       `trim().split(" ")` with fewer than four parts gives the usage line.
       The target is the GM's, or the GM; a non-player target gets
       `INVALID_TARGET`. The item is the first worn one with that id in
       slot order, and the item and option ids have Java's three lookup
       lines. The slot is compared as a string and only an option id above
       0 picks its branch; anything else falls to option 3 with none, so an
       augmented item loses its third option and an unaugmented one gets an
       empty variation. An unknown option id is no option, and the mineral
       is 0. No bonus moves: Java's `removeAugmentation` then
       `setAugmentation` leaves the old options' effects on a worn item and
       applies none of the new. The item list is sent.
     - 2d-40. Done (E13.2d-40, 2026-11-08): `AdminCamera`, new.
       A missing or non-creature target gets `YOUR_TARGET_CANNOT_BE_FOUND`
       before anything is read. The part counts are Java's exact
       `split(" ")` lengths: 12 for `//cam` (ten values read, so the twelfth
       part is required and ignored), 10 for `//camex`, 12 for `//cam3`. A
       non-`int` value raises the handler's exception line. `//cam` uses the
       11-argument `SpecialCamera` constructor, which swaps range and
       duration, so the range typed goes out as the duration; `//camex` uses
       the talker constructor, whose duration goes out as 0. The admin
       copies of Java's `split` (quests, the recall, Aden Lab's, pforge's
       `;` split) gave way to `commons::util::java_split`.
     - 2d-41. Done (E13.2d-41, 2026-11-08): `AdminFightCalculator`, new.
       `AdminElement` moves to batch 4: it needs the item attribute
       subsystem (`ItemInstance` has no attributes here, no
       `item_elementals` table). The picker's tokenizer misses reach the
       handler's exception line; `getAllOfLevel` takes every type, in
       `NpcData`'s hash order (`NpcData::all_of_level`). Two ids build two
       unspawned monsters (`npc::new_detached_monster`, the build half of
       `spawn_npc_entity` split out) at (0, 0, 0), no champion roll,
       deleted afterwards with their despawn listeners; an unknown id is
       `Template is null!`. 10 000 rounds each way through the per-hit
       rolls `swing` now shares (`attack::roll_hit_miss`,
       `roll_shield_use`, `roll_auto_attack_crit`, `auto_attack_damage`),
       Java's `+=` / `*=` random-multiplier pAtk sums, the swapped shld
       row, and `abortAttack()` after each damaged round (an `ActionFailed`
       while mid-swing). Regen is `REGENERATE_HP_RATE × 100000 / period`
       via the new `regen::npc_regen`, split out of the NPC regen tick.
       Gaps: a door has no attack speed in the port; the picker sizes the
       table as a `HashMap`.
     - 2d-42. Done (E13.2d-42, 2026-11-08): `AdminFortSiege`, new, with
       Java's fortress attacker list under it. `Fort` gained `attackers`
       (`_attackerClans`), `registered` (the `fortsiege_clans` rows, loaded
       at boot, written by `InsertFortSiegeClan` / `ClearFortSiegeClans`;
       the census entry is gone) and the `_siegeStartTask` handle. The
       attackers reach `announceToPlayer`, `updatePlayerSiegeStateFlags`
       (side 1), `EnterWorld`, the end's `teleportPlayer(Attacker, TOWN)`
       and `clearSiegeClan`, and `startAutoTask`; a registered clan cannot
       dissolve, and the dissolve's ownership check now covers clan halls
       and the fortress too. The handler: uncaught id parse, the list for a
       missing/unknown id, the "registered" message even for a refused
       duplicate row, `resetDoors` closing then opening every battlefield
       door. Gap: the fortress HQ (`BuildCamp` / siege golem on the
       fortress, Die's and the restart's HQ option) — next.
     - 2d-43. Done (E13.2d-43, 2026-11-08): the fortress headquarters.
       `fortress_hq.xml` and `territory_war_hq.xml` load as `HqZone`s too,
       and `ZoneId.HQ` is any patch (`in_hq_zone`) — Java's `HqZone` drops
       the residence id, so the castle check's same-castle narrowing is
       gone. `BuildCamp` / `CanSummonSiegeGolem` (`siege_deployable`) and
       `place_siege_flag` take the fortress after the castles: battle
       running, clan listed, `MaxFlags` 1. `Fort.flags` feeds
       `attackable_siege_flag`, `killed_siege_flag`, the SIEGEFLAG
       teleport, `Die`'s outpost button and restart 4; `Die` gained the
       fortress button (owner, or the defender on the field) — restart 3
       stays a no-op, as Java's throws on the missing residence zone. The
       end's `removeFlags` deletes the listed attackers' flags only, so a
       flag whose clan was cleared mid-battle stands on. New for castles
       and the fortress alike: `SiegeFlag.reduceCurrentHp`'s "Siege Camp
       is under attack." to the clan, then 20 s of quiet.
     - Found on the way (AdminRegions): Essence's `World` is a **3D**
       region grid — 2048-unit cells and sixteen 2000-unit Z layers
       (`Z_REGION_SIZE`, `calculateRegionZ`), visibility the 3×3×3 block —
       where the port's `region_of` / `regions_adjacent` are 2D. Scheduled
       as 2f below.
     - 2d-44. Done (E13.2d-44, 2026-11-08): `AdminGoto` and `AdminHelp`.
       `//goto`: the `LOCATIONS` table (the second `jail` wins), then an
       online player other than the GM (their heading, the GM's own
       instance), then `//list_positions <name> 1`; every `"admin_goto "`
       in the lowercased command is cut, so a bare `//goto` is the npc
       search, not the usage line. `//help` is an `equals`; `//commands`
       (5 a page, `AdminCommands.xml` order and descriptions, now kept by
       `AdminData`) and `//instancezones` (10 a page, every
       `InstanceNames.xml` row in file order) parse `page=` only when the
       command contains `page`, else page 1 — the second page, as
       `PageBuilder` counts from 0. Gap: Java's runtime-added rights for
       unlisted commands would join the `//commands` list; the port grants
       without adding them.
     - 2d-45. Done (E13.2d-45, 2026-11-08): `AdminOlympiad`. The points
       commands on the targeted noble: `isNumeric` then `Integer.decode`
       (octal `010`, a sign is the syntax line, no token the uncaught
       `NoSuchElementException`); add clamps at 0 and refuses past 1000,
       remove needs a record, set *subtracts* and its range check never
       holds; `getNoblePoints` creates the record. `//olympiad_game` runs
       the `checkplayer` gates (printing `Player:<name>[<id>]`) and takes
       the first free stadium. Gap: the bout is the port's own match
       ceremony; Java's `OlympiadGameNonClassed` and stadium tasks arrive
       with batch 7's olympiad match-making.
     - 2d-46. Done (E13.2d-46, 2026-11-08): `AdminZoneBuild` and
       `ZoneBuildManager`. A new `ZONE_POINT` tele mode turns each click
       into a recorded point ("Point saved [Location] …", the drawing, the
       page, ActionFailed); `ExServerPrimitive` gained points (written
       before the lines). Delete down to one point clears the list; the
       clear blanks each `ZoneBuilderN` drawing with a green point at
       `(0, 0, -32768)`. `//zone_build_save` raises `ADMIN_SAVE_ZONE`
       (claimed in `DlgAnswer` after `USER_ENGAGE`, and one of the Seven
       Signs offer's "other dialogs"); yes writes
       `data/zones/<name>-<millis>.xml` (`ScriptZone`, `NPoly`, first z
       ∓ 1000) and runs `//zone_build_clear`; a failed write reports
       Java's `FileNotFoundException` text.
     - 2d-47. Done (E13.2d-47, 2026-11-08): `AdminRegions`, the last of
       the missing handlers (`AdminElement` waits for batch 4). `world.rs`
       now has Java's region grid: the tile bounds, `OFFSET_X/Y` (144,
       128), `REGIONS_X/Y/Z` (288, 272, 16), `region_z`
       (`calculateRegionZ`: exactly 16000 is layer 16, past the array),
       `world_region` (`getRegion`'s indices, `None` where Java throws) and
       `surrounding_regions` (the 3×3×3 block, clipped below
       `REGIONS_X/Y/Z`). `//region` draws those boxes (own region orange);
       any command containing `clear` erases. The knownlists still run on
       the 2D cells — 2f moves them onto these functions.
     - Next: 2e.
   - 2f. 3D world regions. Done (E13.2f, 2026-11-08): `world::Region` is
     `(x >> 11, y >> 11, calculateRegionZ(z))`; `RegionCell`, the player,
     NPC, door, fence, static and ground-item indices, `region_activation`
     and every broadcast and knownlist query use it. `regions_adjacent` is
     Java's `isSurroundingRegion` (±1 on all three axes, unclipped) and
     `neighbor_regions` walks the 27 cells (the grid-activation sweep now
     schedules 26 neighbours). A move re-derives the cell from the full
     position, so crossing a 2000-unit layer switches region like an XY
     cell does. From z 0 the view is [-2000, 4000). Not kept: Java's
     `getSurroundingRegions` clipping at the grid's last rows, which no
     live object reaches.
   - 2e. Daily-mission handlers no mission uses (`boss`, `fishing`,
     `purge`, `quest`, `siege`, `useitem`). The three `ICondition` handlers
     are registered and never consulted in Java, so they have nothing to
     port.
     - 2e-1. Done (E13.2e-1, 2026-11-08): `boss` (a raid in an instance:
       the killer, or every command-channel/party member within
       `AltPartyRange`, no level check), `fishing` (a won reel-in that
       spent its bait), `purge` (each subjugation gacha reward), `quest`
       (only a `QuestType.DAILY` exit, which no Essence script makes; the
       quest-complete event now carries the type), `siege` (a starting
       castle siege sets the online members of its attacker then defender
       clans `AVAILABLE` outright, a completed entry included; no
       promotion on progress). Fixed on the way: a won reel-in whose bait
       has no catch table stays a win, as Java only logs it.
     - 2e-2. Done (E13.2e-2, 2026-11-08): `useitem` and Java's item reuse.
       Every ported item handler now answers Java's `onItemUse` bool
       (true only at its end; `PetFood` true for a player whatever
       `useFood` did; `ExtractableItems` true on an empty roll). A true
       answer stamps the item's `reuse_delay` (new template fields
       `reuse_delay` / `shared_reuse_group`; a ranged weapon with none gets
       Weapon's 1500), sends `ExUseSharedGroupItem` for a group above 0 and
       fires `useitem` (level window, a non-empty `itemIds` holding the
       item). `UseItem` refuses inside the item's own stamp, then its
       group's, with `reuseData`'s 2305/2304/1914 lines and the gauge,
       ahead of the equip guards. The reuse ids 2303–2305 take Java's
       names. Stamps (`ItemReuses`, keyed by object id) persist in
       `character_item_reuse_save` (no longer a census exclusion): stored
       when still running, restored by item id from the bag then the
       warehouse past Java's 10 ms floor, with no login packet (Java's
       restore sends to a client not yet attached). The rows are not
       deleted on load, because the port loads them with the character
       list; the next store rewrites them. The pet window stamps the owner
       and checks the pet, as Java does. `WeaponType::is_ranged` replaces
       two copies.
     - 2e-3. Done (E13.2e-3, 2026-11-08): the auto-use task's item legs
       and the two daily resets. `AutoUseTaskManager`'s supply items,
       potion and pet potion now go through the item handler: skipped while
       the item's own stamp runs (no group check, no message), stamped on a
       true answer (no gauge), and `OnItemUse` for the first two only.
       `AutoPotionTaskManager` calls the handler bare (no reuse, no event).
       `resetDailySkills` (39199, every `character_skills_save` row of the
       id whatever its restore type, then each online player's live reuse
       of level 1, no packet) and `resetDailyItems` (49782, its
       `character_item_reuse_save` rows, then the stamps on every carried
       copy and the item list resent to anyone carrying one) run after the
       henna reset. Java's offline-only filter is dropped as for the other
       resets. `ExtractableItems` opens a `RESET_ITEMS` box without
       spending it; inert on this dist, where 49782 is an `ItemSkills` box.
     - 2e is complete. Still missing from `onReset`:
       `resetMonsterArenaWeekly`, `resetDailyPouchExtract` (batch 5) and
       `resetDailyPrimeShopData` (batch 8).
3. The main-opcode requests and the root `clientpackets` stragglers (pledge
   war replies, nickname colour/emote, contacts, post fee, fortress info,
   pledge create/ask-join, seed phase, hero words, …). Also
   `ExSaveItemAnnounceSetting` and `ClientSettings`, with the
   `ExItemAnnounce`/`ExRelicsAnnounce` names they hide ("Someone") and the
   `ru` client's name form.
   - The request census (2026-11-08, Java's two packet enums against the
     dispatch and `connection.rs`): 9 main and 142 ex requests with a Java
     handler had no arm. `ProtocolVersion` was a false hit (the connection
     answers it before the dispatch).
   - 3a. Done (E13.3a, 2026-11-08): the main stragglers. The three
     war-request replies act on Java's active requester (a pending request
     on the answering side, or a trade request; `party::invite::
     active_requester`, which also replaces the shots module's copy), though
     no Essence path opens a war ask. Start: a yes with both clans set
     accepts a BLOOD_DECLARATION war (`mutualClanWarAccepted` + store), and
     with no war at all Java throws before clearing the request; a no sends
     626 with no parameter. Stop: a yes ends the war, a no sends 228.
     Surrender: a yes ends the war, a no is logged, and the request is
     turned round (`onTransactionRequest(requestor)`) instead of cleared.
     `RequestNetPing` answers `NetPing` (0xD9) with the in-game minutes.
     `MoveWithDelta`, `RequestPledgeExtendedInfo` and `GameGuardReply`
     (its flag is never read, and no `GameGuardQuery` is ever sent) are
     claimed and do nothing. Main requests left: 1.
   - 3b. Done (E13.3b, 2026-11-08): `RequestChangePetName` (0x93) and the
     pet's own name. A `PetName` component holds Java's `Pet.getName()`:
     empty (`null`) for a fresh pet, never the template's, since `Summon` is
     no `Npc`. The summon restores it from the row, and so does `setName`'s
     collar half (`custom_type2` set to whether it is named, with an
     `InventoryUpdate`). `PetSummonInfo` writes it, the row stores it
     (`NULL` when unset), and the first evolve now really names the pet
     `"<type prefix> <given name>"`. `doesPetNameExist` is a
     `CheckPetName` read against the species' collar id. The gates before it
     run again when it answers; after it come length 3–16 (Java's plain
     text) and then letters/digits plus `PetNameTemplate`. Sm 2312 is renamed
     to Java's `YOU_DO_NOT_HAVE_A_GUARDIAN`; 584, 591 and 695 are added. No
     pet template has a display id, so `ExPetInfo`'s name block never fires
     for a pet. Main requests left: 0.
   - 3c. Done (E13.3c, 2026-11-08): the first Ex stragglers.
     - `RequestWriteHeroWords` (0x05): a hero's words, up to 300 units, are
       kept in memory, and `Hero.shutdown` saves every hero's in the
       shutdown flush after the Olympiad save.
     - `RequestChangeNicknameColor` (0x4C): the first ten colours, the
       title item spent.
     - `RequestResetNickname` (0x4D): title cleared, colour back to
       0xFFFF77. It goes out through the new `broadcast_title_info`, which
       replaces the two copies in clan ranks and admin `//settitle`.
     - `RequestAllAgitInfo` (0x3B): Java's `STATIC_PACKET`, built at the
       first request and resent unchanged after that.
     - Fish ranking (0x18), boss record (0x3D) and change name (0x38) only
       log in Java, so they are claimed silently.
   - 3d. Done (E13.3d, 2026-11-08): the couple socials and four small
     requests.
     - `useCoupleSocial` now runs the player branch: distance 15–125, the
       asker's and the partner's checks in Java's order, then
       `CoupleRequest` on the asker and `ExAskCoupleAction` to the partner.
       If either side is busy, the ask waits for the asker's walk to end
       (`PendingCoupleAsk`, fired from the movement tick's arrivals).
     - `AnswerCoupleAction` (0x7A) handles cancel, approve and refuse.
       Approve faces the pair with `ExRotation` and plays the social on
       both. Java quirks kept: only an answer clears the ask, and an
       out-of-range approval returns before the clear. The clan-hall-siege
       checks are left out because nothing ever sets that flag.
     - `RequestSeedPhase` (0x60): the static seed map.
     - `RequestPostItemFee` (0x6D): the fee, capped at 100 000.
     - `BrEventRankerList` (0x7B): Java's zeroed reply.
     - `RequestAddExpandQuestAlarm` (0x7D): `sendNpcLogList`, sent even when
       the list is empty.
     - `ai_idle` is split out of `can_make_social_action` for the couple
       check.
   - 3e. Done (E13.3e, 2026-11-08): the mail window's contacts.
     - `ContactList` is restored at load from `character_contacts`. It skips
       missing characters, the owner, and the owner's own name, and lives in
       the `Contacts` component.
     - Add (0x84) runs Java's checks in order: exact duplicate, self, 100
       cap, name lookup, then the case-blind duplicate. It writes the
       `REPLACE` row, confirms with `ExConfirmAddingContact` (sent under
       `EX_AGITAUCTION_CMD`'s id, as Java does), and keeps the name as typed.
     - Remove (0x85) needs the exact name.
     - Show (0x86) lists the names in `ConcurrentHashMap` `String.hashCode`
       bucket order.
     - `RequestExFriendListExtended` (0x87) sends the 0x58 `FriendList`,
       class before level.
     - All four are gated on `AllowMail`.
   - 3f. Done (E13.3f, 2026-11-08): friend card, join by name, inzone,
     divide adena, target menu.
     - `RequestFriendDetailInfo` (0x97) sends `ExFriendDetailInfo`. It uses
       an online player's live data, otherwise one `LoadFriendDetail` read of
       the row. The memo cache (`World.friend_memos`) is checked first.
       Online means a client, not an offline trader, and not offline play.
       An unknown name sends nothing, because Java's write throws.
     - `RequestUpdateFriendMemo` (0x98) and `RequestBlockMemo` (0x99) both
       update the friend memo, as Java does:
       - a memo over 50 units is not stored, but the card is still sent;
       - tags are stripped in the cache;
       - a memo naming both "action" and "bypass" is cached empty.
     - `RequestClanAskJoinByName` (0xBC) shares `invite_to_pledge` with
       `RequestJoinPledge`. SM 152 is renamed `THE_TARGET_CANNOT_BE_INVITED`.
     - `RequestInzoneWaitingTime` (0xBD) sends the `/instancezone` window
       with Java's `hide = byte == 0`. The `InstanceZoneInfo` action is
       registered in Java but no ActionData row reaches it.
     - Divide adena (0xE9–0xEB) adds the `AdenaDistribution` component. The
       module doc lists Java's quirks:
       - a second start returns silently;
       - a divide from a non-distributor cancels for everyone;
       - the split goes to the current members;
       - only a shrunk member list cancels;
       - the cancel acts on byte 0;
       - there is no timeout.
     - `RequestTargetActionMenu` (0x100) is a PlayerAction flood row; the
       refusal sends `ActionFailed` at the gate. The object is looked up in
       the region neighbourhood. A visible, targetable, auto-attackable
       object becomes the target; another visible object is left alone; an
       unseen one gets `ActionFailed`. `is_targetable` is split out of
       `handle_action`.
   - 3g. Done (E13.3g, 2026-11-08): `ClientSettings` and the singletons.
     - `game_loop::character::client_settings` ports Java's `ClientSettings`
       over the `CLIENT_SETTINGS` variable. The variable is stored as
       `HashMap.toString()` in Java's bucket order and parsed back the way
       Java splits it.
       - `ExInteractModify` (0x161) sets the party or friend invite filters.
       - `ExSaveItemAnnounceSetting` (0x1A2) stores
         `ANNOUNCE_DISABLED = byte == 1` and echoes it. Enter-world sends the
         stored flag.
       - `ExItemAnnounce` and `ExRelicsAnnounce` name a hidden announcer
         "Someone" (or "Некто" for `ru`).
       - `RequestJoinParty` keeps the invite's loot rule as the
         contribution type before anything else, refused or not.
         `JoinParty` writes that type, plus two zero ints when it is
         non-zero.
     - `RequestJoinParty`'s guards now follow Java's order (`refuse_invite`):
       - offline play;
       - the party bans;
       - the event checks (new `AllowPartyInSameEvent`);
       - in another party;
       - blocked;
       - self;
       - the preferences (sends both SMs);
       - cursed weapon;
       - jail;
       - olympiad, where any participant refuses because one match's two
         players are always on opposite sides;
       - busy requestor, busy target (153, before SM 105);
       - not the leader.

       The branches' own repeats of these checks are gone. SM 3168 is
       renamed to Java's name.
     - `RequestFriendInvite` gains the olympiad and event checks and the
       preferences check.
     - `RequestPCCafeCouponUse` (0x19) only logs, as Java does.
     - `RequestCreatePledge` (0x14F) checks `ClanNameTemplate` against the
       whole name (752) and then calls `create_clan`.
     - `ExOpenHtml` (0x166):
       - type 1 sends `pccafe.htm` when PC café is on;
       - type 5 sends the merchant's page in the premium window, under the
         new `GameAssistant.ini` config.
     - `RequestMultisellList` (0x1A1) opens the list with no npc and type 4.
       `separate_and_send_typed` carries `MultiSellList`'s type byte.
   - 3h. Done (E13.3h, 2026-11-08): crystallization and premium items.
     - `game_loop::items::crystallize` ports `RequestCrystallizeEstimate`
       (0x91), `RequestCrystallizeItemCancel` (0x92) and the full
       `RequestCrystallizeItem`, with `InCrystallize` as
       `Player._inCrystallize`. Only an estimated item can be crystallized,
       which the old narrowed handler ignored.
       - The two requests keep Java's different check orders and answers.
       - The dist's `CrystallizableItems.xml` has no templates or items, so
         every reward is the grade crystal at 100% times the enchant-aware
         `getCrystalCount()`.
       - The crystals go in with no `InventoryUpdate`, as
         `Inventory.addItem` does.
       - `CrystalType` now gives R grades crystal 17371 and needs Crystallize
         level 6 for them, as Java does; EVENT has no gate.
       - SMs 29, 417 and 1064 are renamed to Java's names.
     - Premium items:
       - `character_premium_items` rows are loaded into `PremiumItems`, which
         keeps Java's skip-list order;
       - enter-world sends `ExNotifyPremiumItem` when the list isn't empty;
       - `RequestWithDrawPremiumItem` (0x4F) runs Java's checks (owner and
         empty-list punishments, weight/90%, busy), gives the item, then
         updates or deletes the row;
       - the census no longer lists the table.
     - `helpers::is_processing_transaction` replaces the blessing and enchant
       copies.
   - 3i. Done (E13.3i, 2026-11-08): the party and clan stragglers and the
     status bonus.
     - `game_loop::character::status_bonus` ports `ExSetStatusBonus` (0x194),
       `ExResetStatusBonus` (0x195) and `calculateStatIncreaseSkills`.
       - `compose_base_stats` now adds the `STAT_STR` … `STAT_MEN` points, as
         `BaseStatFinalizer` does; before, spent points moved nothing.
       - Nothing writes `STAT_POINTS`, so each request may spend the whole
         allowance again, as in Java.
       - Skills 45191–45196 follow the final stats in a 1 s pass. A refold
         that moves a base stat asks for one from the stat pump; EnterWorld
         and both requests ask too.
     - `RequestPartyMatchingHistory` (0x11E), `RequestPartyMatchingAnnounce`
       (0x2D4) and `PartyMatchingHistoryTable`: the last 100 rooms, loaded at
       boot newest first and appended (each restart reverses the order, as
       in Java), stored at shutdown. The census no longer lists the table.
     - `RequestNewInvitePartyInquiry` (0x221): Java's checks; only general,
       shout, clan and trade go out, and an unranked player is sent as
       grade 2.
     - `RequestSet/GetPledgeCrestPreset` (0x267/0x268). `Clan.changeClanCrest`
       is now one function, so replacing a crest also drops the old bitmap,
       which the crest set used to skip.
   - 3j. Done (E13.3j, 2026-11-08): the party room packets and the party
     counts, as Java writes them.
     - Packets: `ExPartyRoomMember` and `ExListPartyMatchingWaitingRoom`
       carry the instance re-entry times (the list also the allowed
       instance's template); `ListPartyWaiting` ends with
       `World.getPartyCount()`/`getPartyMemberCount()`.
     - The counts: `World.party_count`/`party_member_count`, with
       `party::create_party` replacing three copies of the party set-up.
       - The leader is never counted, and Java's disband walk takes N − 1 off.
       - `disband_party` now follows that walk: the last member gets a
         `PartySmallWindowDelete`, not the `DeleteAll` the port sent.
       - A declined first invite runs `removePartyMember(requestor, NONE)`:
         SM 203 and the count drifting below zero, as in Java.
       - `LeaveType::None` is gone.
     - Rooms:
       - a removal's `ExPartyRoomMember` is headed by the leaver's type;
       - "the leader has changed" goes out on every removal;
       - creation follows the constructor's order (room window, two
         UserInfos, the list, the SM);
       - titles and max members are taken raw (the port cut titles to 21
         and clamped members to 1);
       - the waiting-list search lowercases only the name.
     - `space::instances::allowed_instance_template` is
       `getPlayerInstance(player, false)`. The inzone window now uses it;
       it had read the current instance.
     - Left as it is: Java keeps the room leader in its member set and
       picks a new leader from that set's hash order. It also leaves a
       leader outside the level band out of their own room. The port's
       registry holds the leader apart.
   - 3k. Done (E13.3k, 2026-11-08): item attributes, the core the
     attribute requests stand on.
     - Storage: `ItemInstance.elementals` (`Elementals`, Java's
       `LinkedHashMap` in insertion order) is loaded from `item_elementals`
       and written by the full save and the exchange item store. Mail
       attachments now load through `item_rows`; they had dropped augments,
       soul crystals and attributes.
     - Templates: `<stat type="windRes">` and the other attribute stats
       become `ItemTemplate.attributes` (`addFunctionTemplate`). Only
       Procella's Old Necklace Lv. 1 and Lv. 4 have any.
     - `getAttackAttribute` (weapons; the template's first attribute, else
       the item's) and `getDefenceAttribute` (armor; template first) are
       ported. They feed:
       - `ItemInfo`'s `ELEMENTAL_ATTRIBUTE` mask bit and block;
       - multisell, which now shows the paired item's real block, checks the
         echo against the window's snapshot, and under
         `maintainEnchantment` carries the attack attribute onto a weapon
         product and the defences onto any other;
       - the world exchange lists, where no attack attribute is type 0, not
         −2.
     - `AttributeFinalizer`'s playable half: the active weapon's own and
       template value of the element adds to power, every worn armor's adds
       to res.
       - `getAttackElement` takes the weapon's attribute before the
         strongest power. It is shared now; the NPC view had its own copy.
       - `calcAttributeBonus` cuts both sides to `int`.
       - `GMViewCharacterInfo` writes the real element and values.
     - `AdminElement` (`//setlh`, `setlc`, `setll`, `setlg`, `setlb`,
       `setlw`, `setls`), quirks kept:
       - clearing an element the item ever held throws in Java's report;
       - its usage line replaces the update and the reports;
       - the unequip and re-equip around the change are a stat refold.
     - The dist's `ElementalAttributeData.xml` is empty, and no item uses
       the `EnchantAttribute` or `ChangeAttributeCrystal` handlers. Admin
       commands and multisell are the only ways an item gets an attribute.
   - 3l. Done (E13.3l, 2026-11-08): the attribute requests.
     - `RequestExRemoveItemAttribute` (0x23): the grade's adena fee, the
       four removal messages and `ExBaseAttributeCancelResult`. It reads the
       attribute as an int cut to a byte, prices S to R99 (0 otherwise), and
       sends the messages with Java's missing and doubled parameters.
     - `ReleaseAttribute` and `ExShowBaseAttributeCancelWindow`: the window
       prices S, S80 and S84 and keeps its last price for any other grade.
       No dist html emits the bypass, so the window cannot open.
     - The change group (0xB3–0xB5): `ExChangeAttributeInfo` with every
       element but the current one (and a 0 object id). The change takes one
       of whatever id the client names before checking anything, then moves
       the attack attribute, or stops where Java throws.
     - `RequestExEnchantItemAttribute` (0x32) returns at once: the request it
       needs comes only from the `EnchantAttribute` handler, and no item uses
       it.
     - `SmParam::ElementName` (`TYPE_ELEMENT_NAME`, 9).
   - 3m. Done (E13.3m, 2026-11-08): the Interlude ferries are gone.
     - The Essence dist has no `vehicles/*` scripts, so nothing calls
       `BoatManager.getNewBoat` and no boat ever sails. The port had spawned
       the four Interlude ferries (Talking–Gludin, Giran–Talking, the
       Innadril tour, Rune–Primeval) at boot, with their shouts and fares.
       They are removed.
     - The boat engine stays, since it is Java's `Boat` and the vehicle
       packets reach it. `spawn_boat` is `getNewBoat` and now carries its
       `AllowBoat` gate. Only tests register routes.
     - Airships are inert the same way. `AirShipManager` builds none, since
       no script calls `getNewAirShip` and no clan airship row can be
       written. `MoveToLocationInAirShip` (0x20) and `MoveToLocationAirShip`
       (0x35) are ported as Java runs them with no airship: the first sends
       `ActionFailed` (or, for a zero-length walk, nothing, because Java
       throws), and the second returns.
   - 3n. Done (E13.3n, 2026-11-08): the shuttles (`game_loop::space::shuttles`).
     - `ShuttleData.xml` spawns its three shuttles (two Magmeld, one Cruma)
       at boot, and `//reload shuttle` deletes and respawns them.
       `ShuttleEngine` runs its six-step cycle: the world doors, the stops'
       door states and `ExShuttleInfo`, then each route.
     - A vehicle flies, so a vertical leg takes |dz| over speed 350. Only
       a path's first point broadcasts `ExShuttleMove`. The path's end runs
       the engine again 10 ms later.
     - Requests 0x7F–0x82 (get on, get off, walk, stop) are ported as Java
       runs them. That includes the get-on seat quirk and the stop answer
       with the packet's boat id.
     - Shuttles are sent on view and region change. UserInfo carries the
       vehicle id, and ExCharInfo carries the seat and the vehicle id.
     - ValidatePosition skips riders, and a teleport takes a rider off.
     - The boat-only checks (`isInBoat`) now need a boat. These are
       get-off, walk, stop, skill enchant and couple action.
     - Not ported: riders follow the shuttle only at leg ends, the stuck
       monitor, and a walk's seat on a player who is on no vehicle.
   - 3o. Done (E13.3o, 2026-11-08): the prime shop (`game_loop::commerce::prime_shop`).
     - `PrimeShop.xml` loads as Java parses it (`data::prime_shop_data`).
       That is nothing unless the list is enabled, and the dist's is not.
       An unknown item ends the parse. `//reload primeshop` re-reads it.
     - Requests 0x89–0x8D and 0xB6 are ported (game points, product list,
       product info, buy, recent list, gift). They answer with
       `ExBRGamePoint`, `ExBRProductList`, `ExBRProductInfo` and
       `ExBRBuyProduct`, which moved here from the limit shop module.
     - A purchase checks things in Java's order: count, level, birthdays,
       day, sale window, account limits, VIP tier and gift, weight and room.
       It then pays in prime points (feeding VIP points when
       `PrimeAffectPoints` is set), adena or hero coins.
     - A gift mails the items to a character found by name
       (`send_system_mail_with_items`).
     - The daily reset clears the products' daily counters.
     - Quirks kept as written:
       - a gift of a missing product, or of a VIP gift, never frees the
         `PrimeShopRequest`;
       - the gift checks the sender's inventory;
       - `getBirthdays` is always 0;
       - the day check ANDs the day number with the mask.
     - `Player.setPrimePoints` moved from `//primepoints` to the module.
   - 3p. Done (E13.3p, 2026-11-08): the commission requests
     (`game_loop::commerce::commission`).
     - `isPlayerAllowedToInteract` needs a `CommissionManager` NPC, and the
       dist has none. So requests 0x9B–0xA3 answer `ExCloseCommission`,
       except the cancel (0x9E), which does nothing.
     - The register request first logs and returns for a bad discount or
       duration type, or a missing voucher or extension item.
     - SKIP(census): the rest of `ItemCommissionManager` (listing,
       register, buy, delete, expiry, boot load) cannot run.
   - 3q. Done (E13.3q, 2026-11-08): the second password
     (`game_loop::client::secondary_auth`).
     - `config/SecondaryAuth.xml` loads (`data::secondary_auth_data`, and
       `//reload secondaryauth`). The dist has it off.
     - With it on, `AuthLogin` gives the client a state loaded from
       `secauth_pwd` and `secauth_wte`. Character select opens the dialog
       until the password is verified.
     - Requests 0xA9–0xAB check, verify, set and change the password:
       Base64(SHA-1), six to eight digits, not forbidden.
     - The wrong attempts carry over. At the limit the login link sends
       `TempBan` and `SendMail` (new link commands), and the client closes
       on the ban answer.
     - Quirks kept: a client from before a reload that turned it on has no
       state, so its requests and select do nothing; a forced save or change
       ends the session with `LeaveWorld`.
   - 3r. Done (E13.3r, 2026-11-08): mentoring
     (`game_loop::social::mentoring`).
     - In Essence `ConfirmMenteeAdd.validate` returns `false`, so no
       contract ever forms. Requests 0xB7–0xBB run as Java runs them in that
       state:
       - a decline sends SM 3700 and SM 3699 when the mentor is online;
       - `ExMentorList` (0x11E) is type 0 with no rows;
       - `ListMenteeWaiting` (0x120) is 1 and no candidates;
       - an offer and a cancel do nothing.
     - SKIP(census): `MentorManager`, `character_mentees`, the buffs and the
       penalty. The chat and trade mentoring bits stay unset.
   - 3s. Done (E13.3s, 2026-11-08): shape shifting
     (`game_loop::items::appearance`, `data::appearance_data`).
     - `AppearanceStones.xml` loads: the restore scroll 94041 and the fixed
       emerald weapon stone 94042. The `Appearance` item handler opens the
       window, and requests 0xC7–0xCA check the target and the extraction
       item, change, restore and cancel as Java does.
     - The look is `ItemInstance::visual_id` with its fixed stone, stored as
       the `visualId` and `visualAppearanceStoneId` item variables. The item
       lists (`VISUAL_ID` mask), the paperdoll, `ExUserInfoEquipSlot`, the
       shortcuts, the lobby, the world exchange list and its copy all show it.
     - `ItemInstance::is_dropable` is all of `Item.isDropable`: transmog,
       augment (`AltAllowAugmentTrade`), look, and the sealed leg, by which
       a "Sealed" item drops on a karma death. The ground drop and the PK
       drop use it.
     - `helpers::has_item_request` is Java's `hasItemRequest` (enchant or
       appearance window). The ten sites that read the enchant window
       alone now use it, and the enchant scroll handler sends its "another
       enchantment" line.
     - Quirks kept: a fixed stone with no row for the weapon spends itself
       for nothing; an open enchant window opens the stone's window with no
       request.
     - SKIP(census): the race leg of `getVisualId`, the visual set skills,
       the lifetimes. No dist stone uses any of them.
   - 3t. Done (E13.3t, 2026-11-08): the beauty shop
     (`game_loop::character::beauty`, `data::beauty_shop_data`).
     - `BeautyShop.xml` loads with Java's shared sex map, so every listed
       race gets Kamael's male list and Ertheia's female list. `EnterWorld`
       sends `ExBeautyItemList`. Requests 0xCD, 0xCE, 0xD0 and 0xE4 show
       the lists, change (adena and tickets 36308), reset and leave.
     - The look is the `visualHairId`, `visualHairColorId` and
       `visualFaceId` variables. UserInfo and ExCharInfo read them first
       (`PlayerView::visual_hair` and so on). `//reload beautyshop` re-reads
       the file.
     - Quirks kept: the colour is always charged and set even with no hair;
       every change failure answers with the face list; a race without data
       sends nothing where Java throws.
   - 3u. Done (E13.3u, 2026-11-08): the compound window
     (`game_loop::items::compound`, `data::combination_items_data`).
     - `CombinationItems.xml` loads in file order (1891 pairs). Requests
       0xF6–0xFC put the two items in and take them out, close, try and
       retry. The try rolls the pair's chance, gives the success or failure
       reward, then takes both items and the commission.
     - `CompoundRequest` is an item request: `hasItemRequest` and Sayune's
       `hasRequests` see it. `//reload combination` re-reads the file. SM
       672 takes its Java name, `YOU_HAVE_SPENT_S1_ADENA`.
     - Quirks kept: the removes, second push and try answer their busy
       checks with `ExEnchantOneFail`; a refused second item stays in the
       request; the reward comes before the takes, and `ExEnchantSucess`
       answers a failure too.
     - SKIP(census): the announce leg, as no dist pair announces.
   - 3v. Done (E13.3v, 2026-11-08): the small info requests.
     - Fortresses (`game_loop::siege::fort_info`): `ExShowFortressInfo`
       now lists the forts loaded (the Orc Fortress, 122) with owner, siege
       state and owned time, in place of the 21 unowned forts of another
       chronicle. 0x3C sends `ExShowFortressSiegeInfo` while the battle
       runs, 0x45 `ExShowFortressMapInfo` (an unknown id gets
       `ActionFailed`). `Fort` carries `fortType` for `getFortSize`.
     - Block detail (0x129): the friend card with the last access
       (`ExBlockDetailInfo` writes `EX_FRIEND_DETAIL_INFO`). The friend
       read now also carries `lastAccess`.
     - Raid boss spawn info (0x12B): each id's `RaidBossStatus` from the
       grand boss registry or the `dbSave` NPC, Baium asleep alive, an
       unknown id dead, in `HashMap` order. An NPC's `isInCombat` is
       `raid_curse::in_combat` (a hate list).
     - 0x46 and 0x12C run nothing in Java. 0x102 answers an Ertheia only,
       and would throw for one (no skill 17943 in the dist).
     - SKIP(census): the fortress packets' commander legs, as
       `FortSiege.ini` lists no Orc Fortress commanders.
   - 3w. Done (E13.3w, 2026-11-08): the upgrade windows
     (`game_loop::items::equipment_upgrade`, `data::equipment_upgrade_data`,
     `data::equipment_upgrade_normal_data`).
     - `EquipmentUpgradeData.xml` (74 recipes) and
       `EquipmentUpgradeNormalData.xml` (1140) load as Java reads them.
       `//reload equipmentupgrade` re-reads both, failing every open normal
       window first.
     - 0x138 upgrades Ferris's window: the item at its enchant, materials
       and adena to the result, carrying the augmentation, attributes,
       soul crystal options and look; the answer comes 500 ms after the
       item list.
     - 0x163 runs the normal upgrade as Java does, though nothing opens its
       window: the commission, the chance, the bonus roll, the failure
       items.
     - Quirks kept: the normal upgrade destroys whatever item it was sent
       and always answers success; the soul crystal options move up a
       slot; the attribute carry skips items with their own.
   - 3x. Done (E13.3x, 2026-11-08): olympiad match making
     (`game_loop::olympiad::match_making`).
     - 0x17A registers through the Olympiad window: the prison, event,
       zone and window-end gates, then the 4th class at 75 and the 80%
       inventory, answered with the result, `ExOlympiadInfo` state 2 and
       `ExOlympiadRecord`. 0x17B leaves the list; 0x1A3 sends the record.
     - `registerNoble` / `unRegisterNoble` now run as Essence's: no class
       gate on register, the gate order and messages of the Essence
       manager, the event check after the noble record. The olympiad SM
       names are Java's.
     - The window's remaining time and the registration close read the
       wall-clock `_compEnd`, as Java does; `comp_end_tick` is gone.
     - The record's previous season is the base class's top EOM row (now
       with its losses), ranked among all classes, as Java's query reads.
     - SKIP(census): the per-IP olympiad dualbox limit, off on the dist.
   - 3y. Done (E13.3y, 2026-11-08): the castle war mercenaries
     (`game_loop::siege::castle_war`).
     - 0x189-0x18F: the recruiting flag and reward share, the castle,
       siege HUD, attacker, defender and member windows, and joining or
       leaving under a `***-NNN` alias.
     - A mercenary takes the hiring clan while hired (Java swaps `_clan`),
       shows the alias in UserInfo and ExCharInfo with no title, cannot
       chat, and neither side of the hire auto-attacks the other. The
       hire survives a relog (`updateMercenary`).
     - `clan_mercenary` loads with the clans; the alias counter is Java's
       static one. `castle.dynamicTreasury` loads as the temporary
       treasury.
     - The siege end mails the winner's mercenaries their share and every
       side lets its mercenaries go; `saveSiegeClan` releases a
       registering clan's members.
     - `RequestJoinSiege` now answers with the side's list, refuses a
       clanless sender, and keeps a recruiting clan with mercenaries
       registered, as Essence does.
     - Quirks kept: leaving without a hire clears the clan; the member
       list marks every row as the viewer's; offline releases wipe every
       character's `isMercenary`.
   - 3z. Done (E13.3z, 2026-11-09): the PvP book list and the castle war
     observer.
     - 0x190 answers Java's placeholder `PvpBookList`: one made-up killer,
       killed now.
     - 0x199 puts the player in observer mode at a player on a running
       siege's field (the Broadcasting Tower's `enterObserverMode`),
       refusing a summoner and an event player as Java does.
     - 0x191 and 0x192 have no handler in Java.
   - 3aa. Done (E13.3aa, 2026-11-09): the PK penalty list.
     - `World._pkPlayers` and `_lastPkTime` with `addPkPlayer`'s 30-entry
       push-out, hooked where Java calls `setPkKills` / `setReputation`
       (PK and PvP kills, fake player kills, `PkCount`, the cursed weapons,
       the karma burn-off, the prison, `//setpk`), at login and at logout.
     - 0x1C2 / 0x1C3 answer `ExPkPenaltyList` / `ExPkPenaltyListOnlyLoc`,
       empty on this dist (`PkPenaltyList = False`).
     - Found unported on the way: the `KarmaCount` effect and the death's
       "Karma reduction tempfix" in `Player.doDie`.
   - 3ab. Done (E13.3ab, 2026-11-09): the penalty items.
     - The death drop no longer reaches the ground: `onDieDropItem` moves
       each item into the penalty bag (`ItemPenalty`, `loc="PENALTY"`) with
       an `ExPenaltyItemDrop` broadcast, an `item_restore` row and
       `ExPenaltyItemInfo`; the limit is checked after each item.
     - 0x1EA lists the bag newest first; 0x1EB buys an item back for
       `PkPenaltyRestoreAdenaCost` adena or `PkPenaltyRestoreLCoinCost` L-Coin
       and mails the price to a player killer.
     - Java's 30-entry push-out (owner 0 on the item, the row kept), the
       stack merge and the day-only `dateLost` are kept.
   - 3ac. Done (E13.3ac, 2026-11-09): the surveillance list.
     - 0x1EC-0x1EE: the list window (hash order, offline rows from the
       `CharInfoTable` stand-in), add (10 at most) and delete with Java's
       messages, `character_surveillances` rows, and the empty
       `RelationChanged` Java sends.
     - The watcher sees `RELATION_SURVEILLANCE` (bit 31, now written as the
       unsigned long), and a watched player's logout sends the offline
       message and `ExUserWatcherTargetStatus`.
     - The name table now keeps names as written plus level and class
       (loaded at boot, refreshed at character select and logout), so
       `getNameById` no longer answers lowercased.
   - 3ad. Done (E13.3ad, 2026-11-09): the multi-enchant window.
     - 0x22E start (a plain scroll only), 0x232 the slot list with the
       multi rate list, 0x233 the run, 0x22F view result, 0x230 finish.
     - The run takes one scroll per slot by item id, steps successes by
       `Rnd.get(min, max)` up to the max, and fails through the blessed,
       cursed, challenge point, black coupon and crystal paths; failed slots
       go to 0, and the fail rewards are stored with Java's (0, 0) pads.
     - Java quirks kept: fewer scrolls than slots drops the request
       silently, an empty failure list writes an extra 0, the late flag keeps
       the successes for the view request, and no rates refresh follows a
       run (Java's request is still processing). Items are not unequipped.
   - 3ae. Done (E13.3ae, 2026-11-09): the auto peel.
     - 0x246 ready, 0x247 peel, 0x248 stop on Java's `AutoPeelRequest` (an
       item request); the extract answers with `ExResultItemAutoPeel`, a
       closed window with zero counts, an idle request with the stop.
     - Death and teleport stop it; `UseItem` and the collection window wait
       for it.
     - `ExtractableItems` brought up to Essence: the 80% message, the destroy
       message, the extract rate, enchanted products, the prime point, PC
       point and honor coin products, Java's repeat skip, the per-item
       messages and "Failed to change the item".
     - Java quirks kept: the request keeps its box past the last one, so the
       next peel fails in the handler; a refused `addRequest` still peels;
       the PC point packet carries the new total. Messages come in grant
       order, not Java's identity hash order.
   - 3af. Done (E13.3af, 2026-11-09): the variation window and the dual
     inventory.
     - 0x249-0x24B read their bodies and answer nothing: Java's open handler
       is commented out and nothing creates the `VariationRequest` the other
       two read.
     - 0x269: the A/B paperdoll sets, restored at enter world (A from the
       worn paperdoll, B empty), recorded by `useEquippableItem` for the
       clicked item only, and swapped by taking off what differs and
       equipping the set's items; `ExDualInventorySwap` answers each.
     - The variables are written through on each change rather than at
       `storeMe`.
   - 3ag. Done (E13.3ag, 2026-11-09): the SP extract.
     - 0x26A the info (Java's fixed costs, the day's count of 5), 0x26B the
       extract: 50M SP and 3M adena for one SP Pouch, counted in
       `DAILY_EXTRACT_ITEM98232`; a refused extract answers nothing.
     - The daily reset's `resetDailyPouchExtract` clears the count.
   - 3ah. Done (E13.3ah, 2026-11-09): the probability lists.
     - 0x2B0 a box's sure and rolled products (min count, `minEnchant`, a
       zero chance), 0x2B3 a mineral's options per group in id order for a
       held target, 0x2B5 a normal upgrade's chance and bonus chance, 0x2B6 a
       combination pair's chance.
     - Java's `VariationProbList` throws on a mineral with no variation; the
       port answers nothing there.
   - 3ai. Done (E13.3ai, 2026-11-09): the character styles and the upgrade
     probability.
     - `CharacterStylesData` (150 styles in four categories); 0x2CF the four
       lists (the weapon's with both dual slots), 0x2D0 the unlock for one
       of a style's costs, 0x2D1 the select for the category's swap cost,
       0x2D2 the favorites, 0x2D5 the unlock's removal for its extraction
       cost.
     - Variables as Java names them, Java's null category included; the
       weapon looks need the worn weapon's type, the armor look dresses the
       chest; both reach the user info, the char info and the char select.
       A kill effect plays on the victim, the chat background rides the say
       tail and the party room.
     - Java's `canUse` inverted race/sex/class tests kept; the unregister
       throws after the cost when the slot's active style was never set.
       The select's `reloadEquippedItems` is not modelled (the user info is
       resent instead).
     - 0x2D6 answers 100% for a known upgrade, as Java.
   - The request census re-run (2026-11-09): the dispatch names all 460 of
     Java's Ex handlers, and the main requests were at 0 since 3b. Batch 3
     is complete.
   - Batches 4–9 below were listed before the request census, and batch 3
     ported most of what they name (attribute with `ReleaseAttribute` and
     `AdminElement`, compound, variation, blessing, both equipment
     upgrades, multi-enchant, auto peel, prob lists, commission, dual
     inventory, SP extract, mentoring, surveillance, second password,
     mercenaries, fortress info, prime shop, character styles, shuttles and
     airships). They now run as a sweep of what is still missing: the Java
     managers and data tables, and the SKIP markers whose reasons came from
     the Interlude dist.
   - 4a. Done (E13.4a, 2026-11-09): item lifetime and the stale SKIP markers.
     - The manager census (`managers`, `taskmanagers`, `data`, `cache`,
       `mechanics` class names against the port and this PLAN) left
       `ItemLifeTimeTaskManager` and `SpawnGroupTaskManager` (next), besides
       framework classes (event holders, the old `Condition*` family,
       holders) and `DatabaseIdManager` (the id pool).
     - Time-limited items (`game_loop::items::item_lifetime`): 746 Essence
       items declare a `time`. `ItemInstance.time` is Java's `_time` (epoch
       millis, i64 like the column), stamped at creation; the item packets
       write the remaining seconds or -9999; a 1 s sweep and the enter world
       check end them (`endOfLife`: unequip, destroy, SM 6153); the warehouse
       too. Death drop, crystallize and refine read the instance.
     - Whole items now move as they are through the warehouse, freight,
       trades, both private stores and mail: they kept only id, count,
       enchant and mana, and so lost augment, attributes, soul crystals and
       now the expiry. A split stack is still a new item, as `createItem`.
     - The refine check gains Java's hero and common refusals; no Essence
       item is `is_pvp`.
     - `OpenDoor`'s fort half (`door.getFort() != null`) is ported through
       `fort_of_door`. The `nextAction` CAST and NPC instant-cast markers
       were re-censused on Essence (no CAST, 19 instant skills in no NPC or
       pet list) and still hold.
   - 4b. Done (E13.4b, 2026-11-09): `PetSkillData`.
     - `SpawnGroupTaskManager` is unreachable: no Essence spawn group sets
       `selection` or `maximumNpc`, so every group is `ALL` and
       `onUnitDeath` returns before it queues.
     - A stricter census (the dist XML files no port code names) found
       `PetSkillData.xml`, `EnchantItemOptions.xml`,
       `RaidDropAnnounceData.xml`, `DynamicExpRates.xml` and `Rebirth`
       unported (`ElementalAttributeData.xml` is empty, `MentorCoins.xml`
       is mentoring's, `Scripts.xml` is Java's loader list). It also found
       the castle tax still Interlude's: Essence's
       `getCastleTaxRate`/`handleTaxPayment` are global (Giran's plus
       Goddard's percent, paid into their temporary treasuries), and
       `TreasureManager` moves those on Mondays.
     - `data::pet_skill_data` loads the rows Java keeps (a skill that does
       not exist is dropped). `ServitorSkillUse` takes its level from
       `getAvailableLevel` instead of the servitor template's skill list;
       the two auto use lookups fall back to `getKnownSkill` after the
       summon's own skills.
   - 4c. Done (E13.4c, 2026-11-09): the Essence castle tax and
     `TreasureManager` (`siege::treasury`, `siege::treasure`).
     - Every merchant and multisell charges Giran's plus Goddard's buy
       percent (`Npc.getCastleTaxRate` ignores the NPC);
       `handleTaxPayment` puts each one's percent of the payment into its
       temporary treasury (`addToTreasuryTemp`): a buy's whole taxed total,
       a multisell's tax slice (taxed again, as Java).
     - A neutral castle's percent is the owner's `TAX_RATE_<id>`, set at the
       chamberlain (`manage_taxes`, `change_tax`: capped at 10, not
       floored); `BuyTaxForNeutralSide` is read and unused, as in Java.
     - `TreasureManager`: `TREASURE_MANAGER_NEXT_RUN`, Java's calendar
       quirks (Sunday-first week, the day count from today's weekday, the
       15 s rerun), the DB column read and reset while memory keeps its
       value.
     - The liege cascade (`addToTreasury`) has no Essence caller and is
       gone; the tax zone serves the manor seeds only.
   - 4d. Done (E13.4d, 2026-11-09): `RaidDropAnnounceData`,
     `DynamicExpRateData` and the instance rates.
     - A raid boss (not a minion) tells each drop around itself (1208) and
       sends `ExRaidDropItemAnnounce` (0x241) to every player for up to three
       listed items; the drop owner follows `ItemManager.createItem` (the
       CC leader of a raid without `AutoLootRaids`, else the looter for 15 s
       without `AutoLoot`).
     - `Npc.getExpReward`/`getSpReward`: the dynamic table at the killer's
       (or party's) level when any row differs from 1 (the dist is all
       ones, so off), else the instance's `<rates>` or `RateInstance*`, else
       `RateXp`/`RateSp`; the party bonus reads the instance party rates the
       same way.
   - 4e. Done (E13.4e, 2026-11-09): `EnchantItemOptionsData`
     (`data/EnchantItemOptions.xml`, the loader's skip quirks kept).
     - A worn item's options for its enchant level apply at equip and enter
       world and come off at unequip or destroy; a level change on a worn
       item (`setEnchantLevel`: enchant, multi-enchant, admin `//setXX`,
       which now also swaps an agathion's skills) clears the old level's
       and applies the new one's.
     - The item packets write no enchant effect, as Java's commented-out
       mask; an option is one buff per id, so Java's repeated applications
       collapse (module doc).
   - 4f. Done (E13.4f, 2026-11-09): `RebirthManager` and the `Rebirth`
     bypass handler (`Custom/Rebirth.ini`, NPC 70001;
     `character::rebirth`).
     - The `rebirth_system` table is loaded at boot into `World::rebirths`
       and written through: the first rebirth inserts the row, a later one
       updates it, and the chosen skills are an `UPDATE` of that row.
     - A rebirth checks Java's gates in order, takes the price silently,
       and stores the count. It then drops the level to 1 (only above
       level 1's exp), sets the base class, and forgets every learned skill
       that is neither whitelisted nor in a protected group
       (`ProtectedTree`, the pledge trees, the class chain's root). It gives
       every available skill, regives noble, hero and rebirth skills, and
       saves. Last come the tokens, the effects, the announcements and the
       main window.
     - Skill purchase, preview and reset (with the FULL/MID/none refund)
       follow Java's pool parsing quirks (`split(",")`, `HashMap` order),
       and `rewardSkills` gives the chosen skills back while the feature is
       on.
     - Item, option and clan skills live outside the skill book, so the
       wipe leaves them alone (module doc).
   - 4g. Done (E13.4g, 2026-11-09): `MonsterRaceManager` re-ported from
     Essence (`activities::monster_race`), with the `mdt_bets` lane seed
     (migration `m20261109_000001`).
     - The cycle sends Essence's derby system messages (816–826), the two
       race sounds and the boards on Java's beats. The broadcast reaches
       every creature in a derby zone, so a summon there forwards each
       packet to its owner once more.
     - Placings are lane indices (0..=7), as `mdt_history` stores them;
       the messages and pages add one. Odds are one per stored lane, and
       a winner with no odd repeats the race end, as Java's throw does.
     - Essence has no item 4443, so a purchase spends the adena, clears the
       picks and stops. Ticket lookups are `history[raceId - 1]`, `%.Nf`
       rounds half up, cash-out sends the destroy/earn lines and "Chat 0",
       and an unparsable number sends nothing.
     - Fences, the summon effect table and the localisation were already
       ported.
     - `ElementalAttributeData` is inert on Essence: the data file is an
       empty `<list>` and no item uses the `EnchantAttribute` handler that
       opens `RequestExEnchantItemAttribute`. `AttributeSystem.ini` only
       feeds its chance table, so both go to the config census.
   - Batch 9's sweep is complete. Next: batch 10, the server-packet and
     config-key census, then the red-test triage. 10a: the twelve Java
     config files no loader reads: `AttributeSystem.ini`, `FortSiege.ini`,
     `Interface.ini`, and Custom `MerchantZeroSellPrice`, `CancelReturn`,
     `Timeline`, `ServerTime`, `FreeMounts`, `ClassBalance`,
     `CustomDepositableItems`, `ScreenWelcomeMessage`, `NpcStatMultipliers`.
   - 10a-1. Done (E13.10a-1, 2026-11-09): six Custom configs read and
     applied (`config::custom_misc`).
     - `MerchantZeroSellPrice`: the sell window lists price 0, a sale pays
       nothing and a buy-back neither checks nor takes adena.
     - `ServerTime`: `.time` adds "Server time is H:mm." (UTC).
     - `FreeMounts`: `rewardSkills` learns 49991/49992 and the save leaves
       them out. In Essence those ids are NPC M. Def. skills, kept as Java
       has them.
     - `ScreenWelcomeMessage`: the screen message at enter world.
     - `CustomDepositableItems`: the template's depositable flag becomes
       "not a quest item", or always true with `DepositableQuestItems`.
       Parsing now keeps the XML flag as is, the warehouse's quest-item
       check standing for Java's `isAvailable` type2 test.
     - `NpcStatMultipliers`: Monster, RaidBoss/GrandBoss, Guard and
       Defender templates scale at load and on `//reload npc`.
     - `rewardSkills` gained the race skill tree step it was missing. Essence
       ships no `raceSkillTree` data, so it grants nothing on this dist.
   - 10a-2. Done (E13.10a-2, 2026-11-09): `Custom/CancelReturn.ini` in
     `DispelAll`, `DispelByCategory` and `DispelBySlotProbability`
     (`skills::effects::dispel`).
     - When on and not gated off (a player's cancel with `ReturnPlayer` off,
       a monster's or raid's with `ReturnMonster` off, an Olympiad player
       without `ReturnPlayerOlys`), what the cancel took comes back after
       `TimeToReturn`. Each skill returns with `abnormalTime` less the whole
       seconds since it landed, unless the target has it again. Only a
       player or a summon with its player online, alive, gets anything:
       Java's task throws on any other NPC.
     - Quirks kept: `DispelAll`'s returning form takes every active effect
       (debuffs and irreplaceable ones too) and gives them all back; the
       category one takes `STAT_SKILL` picks it would otherwise leave and
       never returns them. The give-back reapplies the continuous effects,
       as `StealAbnormal` does.
     - Gaps closed without the config: `DispelByCategory` skips raid
       targets and leaves the `STAT_SKILL` family on;
       `DispelBySlotProbability` skips raid targets and irreplaceable
       effects, drops the `STAT_SKILL` family from its list and rolls for
       every effect before the type check, as Java's predicate does.
   - 10a-3. Done (E13.10a-3, 2026-11-09): `Custom/ClassBalance.ini`
     (`config::class_balance`, `combat::class_balance`): the 37 per-class
     tables, read where Java reads them.
     - Crit chance (auto, physical skill, magic) multiplies before the
       clamp; crit damage on `criticalDamage`; blow damage on the result and
       the target's blow defence on its pDef; `EnergyDamage` on the result
       (Java's energy defence term is applied after the damage, so it is
       dead and left out).
     - The PvP/PvE bonus folds both multipliers in, each read for the
       attacker's class (Java's `targetPlayer = attacker.asPlayer()`). The
       PvE level penalty now needs a player attacker (or a summon's owner,
       whose level it reads) and spares raid minions, as Java does.
     - Skill mastery chance, a playable's skill reuse (truncated), the
       non-item `Heal`/`HpCpHeal` amount (casts now record whether an item
       started them), and the EXP/SP of a solo kill and a party share.
     - A summon reads its owner's class. Java throws on a bad entry and
       aborts the load; the port warns and skips it.
   - 10a-4. Done (E13.10a-4, 2026-11-09): `FortSiege.ini`
     (`config::fort_siege`, read with Java's `Integer.decode`).
     `AttackerMaxClans`, `MaxFlags`, `SiegeClanMinLevel` (the take-fort and
     flag skills) and `SuspiciousMerchantRespawnDelay` replace the
     constants. Essence's one fortress (`OrcFortess`) runs a fixed 30
     minutes, so `SiegeLength`, `CountDownLength` and the commander and
     flag lists are loaded but unreachable; `JustToTerritory` has no reader
     in Java either.
     - `AttributeSystem.ini` feeds only `ElementalAttributeData`, which is
       inert on Essence (empty data, no `EnchantAttribute` item); not
       loaded.
     - `Interface.ini` drives Java's Swing GUI and the account tools; the
       port has no GUI, so it is not loaded.
   - 10a-5. Done (E13.10a-5, 2026-11-09): `Siege.ini` (`config::siege`).
     `SiegeLength` (60 in the dist, was 120), `MaxFlags`,
     `SiegeClanMinLevel` (3 in the dist, was 5; registration and the clan
     siege skills), `Attacker/DefenderMaxClans` and `BloodAllianceReward`
     replace the constants. `startSiege` spawns the castle's `Relic`
     (Giran 36792, Aden 36793) before the towers; other castles log Java's
     "Cannot spawn Relic!".
     - `MercenaryCastleWarCastleSiegeHudInfo` (0xFE 0x238), sent as
       `SiegeManager.sendSiegeInfo`. At enter world it goes out for each
       castle whose siege starts within a day or runs. At siege start it
       goes to everyone. `startInfoTask` sends it an hour before the date
       and is re-armed at boot, at the date roll and when the owner picks
       the hour; a re-arm supersedes the old task, as Java's `cancel`
       does. While the siege runs, the countdown uses the date it started
       under (`Siege.siege_date_at_start`), since the port rolls
       `castle.siege_date` at start and Java rolls it at the end.
     - `AttackerRespawn`: a dead attacker in a running siege's zone waits
       the delay (Java's `DeathTask`), with "You will be re-spawned in N
       seconds" when it is above 0. `portPlayer` is split out of
       `handle_request_restart_point`. Kept from Java: the delayed restart
       doesn't check again that the player is dead.
     - `SiegeCycle` is loaded; Java's `setNextSiegeDate` (the two-week
       cycle with `maxConcurrent`) is the next batch, since the port still
       takes dates from `SiegeSchedule.xml` slots.
   - 10a-5b. Done (E13.10a-5b, 2026-11-09): the castle siege's dates
     re-ported from Java. The port used to take each date from the next
     `SiegeSchedule.xml` slot, roll it when the siege started, and close
     registration 24 h before; none of that was Java's.
     - `setNextSiegeDate`: from the stored date (or now, if that is past)
       the week's schedule day and hour, plus `SiegeCycle` weeks when that
       is behind now. Computed in UTC with a Sunday-first week
       (`Locale.US`), which gives the "two weeks from now" of Java's
       comment. Kept from Java: the milliseconds are never cleared.
     - `maxConcurrent` is checked against the dates registered within a
       second (`CastleManager.getSiegeDates`). Under the cap the date is
       registered, "S1 has announced the next castle siege time." is
       broadcast, and `_isRegistrationOver` is cleared. Over it the date
       still moves but registration stays over.
     - Boot runs `startAutoTask` (`correctSiegeDateTime`, the chain, the
       info task) only for enabled castles. `endSiege`'s `saveCastleSiege`
       sets the next date and opens the owner's 24 h hour pick, saves and
       restarts the auto-task, so the chain now ends at `startSiege`. A
       replaced chain's hops are no-ops (`SiegeStart.seq`, Java's
       `cancel`).
     - `startSiege` with no attackers is cancelled, as in Java. The SM is
       295 when the castle is owned (the owner gets the blood-alliance
       reward) and 846 when it isn't. The date then moves on.
     - Registration follows Essence's `checkIfCanRegister`: no deadline
       (the `RegistrationOver` refusal is gone); Gludio refuses level-5+
       clans (SM 4397); the same-day rule compares the siege dates'
       weekdays.
     - `_isRegistrationOver` is a stored flag, set by the 24 h rung and
       by `setNextSiegeDate`. Only the owner's defender approval reads it.
       `SiegeDefenderList`'s "valid registration" is the castle's
       `isTimeRegistrationOver`.
     - `SiegeInfo`'s hour options and `isSiegeTimeValid` use the stored
       date's day. Kept from Java: the 12-hour `Calendar.HOUR` compare,
       so 04:00 passes for a listed 16.
     - `SiegeSchedule.xml` loads with Java's defaults: Sunday, 16,
       `maxConcurrent` 5, `siegeEnabled` false. Numeric days are read too.
       The dist enables Giran and Goddard only.
     - The HUD's running countdown now reads the castle date (which no
       longer rolls at start), so `Siege.siege_date_at_start` is gone.
   - 10a-6. Done (E13.10a-6, 2026-11-09): `Custom/Timeline.ini`
     (`config::timeline`, on in the dist on port 8090).
     - `TimelineManager` lives in `game_loop::upkeep::timeline`. It holds
       the registered events: `LongTimeEvent`s still to end, and
       `SevenSignsDungeons`' daily 22:00 for two hours. It also reads
       grand-boss respawns, raid respawns (a new
       `World.boss_respawn_times`, Java's
       `DatabaseSpawnManager._storedInfo`, kept by boot and the
       alive/death writes), castle sieges for `SiegeLength`, and the
       Olympiad's competition days.
     - `TimelineWebServer` is `network::web::timeline`, a tokio listener
       started after the game port. Routes: `/`, `/timeline` and
       `/timeline/` serve the HTML strip (two lanes by category priority,
       60 s refresh); `/timeline/events.json` serves the days from today;
       other paths get 404 and other methods 405. Each request asks the
       game thread through `GameEvent::Timeline` and gets back the body
       it renders.
     - Differences: days and hours are UTC (the port's clock), not the
       server's zone; one request per connection (no keep-alive).
   - 10a is complete: all twelve config files are read or documented as
     inert.
   - 10b, the config-key census. Every key of the loaded files was matched
     against the port's readers, and every Java constant against its
     readers outside the config classes.
     - Gaps found, in sub-batches:
       - 10b-1: the buff start and finish messages
         (`ShowEffectMessagesOnLogin`), `AltStoreToggles`,
         `MultisellAmountLimit`, `MaxNewbieBuffLevel`,
         `LogServerLoadTimes`.
       - 10b-2: the LCoin drop keys, `PremiumOnlyFishing` (which became
         a full fishing parity pass).
       - 10b-3: `KickMissingHWID`/`MaxPlayersPerHWID`,
         `BookmarkConsumeItemId`, the fortress function fees,
         NoblessMaster's item, the TrainingCamp duration and rates.
       - 10b-4: the VillageMaster `Subclass` bypass, which the port lacks
         entirely, with `AltSubclassEverywhere`.
       - 10b-5: `OlympiadHideNames`' true path (the dist runs False,
         which is what the port does): the visible name, title and clan
         overrides in the stadium, `Player.getName`, `ExCharInfo`'s rank,
         `ExOlympiadUserInfo` and `Participant`.
       - 10b-6 (found in 10b-2, not config): `Player.canDuel`'s full gate
         list (the port checks combat, HP/MP and an existing duel; Java
         also checks jail, trade/store, transformation, fishing, mounts,
         olympiad, sieges and the no-duel zones), and
         `AbstractRefinePacket.isValid`'s player checks (store, trade,
         dead, paralyzed, fishing, sitting, cursed weapon, enchant,
         transaction).
     - Dead in Java too (no reader outside the config class): the
       Festival, Ballista, Blood Alliance, Blood Oath and Knights' Epaulette
       points; ClanLevel6–10 Cost/Requirement;
       `IntervalOfAntharasSpawn`/`RandomOfAntharasSpawn`; `PathnodePath`;
       the `FeeDelete*` keys; the `Ability*` keys;
       `MentorPenaltyForMenteeComplete`; `PrecautionaryRestartChecks`;
       TrainingCamp `PremiumOnly`/`MinLevel`/`MaxLevel`.
     - Unreachable: `MentorPenaltyForMenteeLeave`, since Essence's
       `ConfirmMenteeAdd.validate` returns false and no contract can exist
       (`social::mentoring`). The IdManager keys have no BitSet to size.
       `AvoidObstructedPathNodes` waits on geodata.
   - 10b-1. Done (E13.10b-1, 2026-11-09).
     - `BuffInfo`'s messages, which the port never sent.
       - Start (`initializeEffects`): SM 110 `YOU_FEEL_THE_S1_EFFECT`, or
         SM 46 for a toggle. Sent to a player effected that has entered
         the world, or always with `ShowEffectMessagesOnLogin` (False).
         Skipped for a skill that hides its messages (the
         `isHidingMessages` tag, or operate type P/A5/A6/TG; new
         `Skill.hiding_messages`), an aura (A5/A6/AU; new `Skill.aura`),
         and a buff not displayed to its bearer.
       - `hideStartMessage` is Java's `!instant`:
         `apply_continuous_effects` and `apply_skill_effects_timed` take
         it. Set for the login restore and a reflected debuff.
       - Finish (`finishEffects`): `FinishType` Normal/Removed/Silent,
         taken by the new `finish_buff`. `handle_buff_expire` is Removed,
         as Java's `stopSkillEffects` and `remove(info)` are. The timer is
         Normal. The trigger re-fires Java marks SILENT are Silent. A toggle
         says SM 335 `S1_HAS_BEEN_ABORTED`, Removed SM 749 `THE_EFFECT_OF_
         S1_HAS_BEEN_REMOVED`, and Normal on anything but a passive SM 92
         `S1_HAS_WORN_OFF`. Sent to the player, or a summon's owner.
       - A buff stacked over or evicted by the slot cap gets SM 749 before
         the new one's start message (`addActive`'s `remove(existingInfo)`).
     - Fixed on the way: `handle_buff_expire_inner` returned early in an
       olympiad match, so no buff on a participant ever came off. Java
       refuses only `ResurrectionSpecial`'s revive there.
     - `AltStoreToggles` (True): toggles are stored at logout (a necessary
       toggle always), and `deleteAbnormalOnLeave` (three skills on this
       dist; new `Skill.delete_abnormal_on_leave`) is skipped. Kept from
       Java: the stored time is `getTime()` with no floor, so a no-expiry
       buff stores -1, and the loader keeps non-positive rows, which
       restore with the skill's own time. A toggle comes back on after a
       relog.
     - `MultisellAmountLimit` (10000) replaces the hard-coded 999999.
     - `MaxNewbieBuffLevel` (0 on this dist; the port had Salvation's 40).
       SupportMagic answers the high-level page past the low-level gate,
       and the Newbie Guides send their page with the support-magic button
       cut out. The guide script was still Salvation's: it gains Kamael's
       guide 34110, Essence's shot rewards 91927/91928 and the `_a` voice
       lines. SupportMagic's servitor verb now buffs the servitor
       (`SUMMON_BUFFS` and Haste), where it always answered "no summon".
     - `LogServerLoadTimes` (False): each boot section logs the previous
       one's time, in Java's `formatDuration` form.
     - Differences: Java's `setInUse` (a buff kept but suspended under an
       irreplaceable one) is not modelled; the port refuses or replaces
       instead, so its messages are not sent.
   - 10b-2. Done (E13.10b-2, 2026-11-09).
     - `LCoinDropEnable` and the four LCoin keys, and `BossDropEnable`
       (read before, never applied): `NpcData::apply_config_drops` adds
       the lines at startup, as `parseDocument` does. LCoin goes on every
       type containing `Monster` and not `boss` from
       `LCoinMinimumMonsterLevel` up; the boss list on `RaidBoss` types in
       the level band.
     - Drop lists are now sorted on load, death/spoil/fortune by chance
       high to low and each group's items low to high
       (`DropGroupHolder.sortByChance`). The port kept file order, which
       changes which line an occurrence cap or a group roll reaches.
     - `PremiumOnlyFishing` (new `PremiumConfig.only_fishing`), and with
       it `Fishing` re-ported check for check:
       - `ExRequestAutoFish` reads its byte: non-zero starts (a no-op
         while fishing), zero stops with SM 1460. The port toggled.
       - `castLine` in Java's order, each refusal with its message and an
         `ActionFailed`: fishing disabled, `canFish` (dead, fake death,
         action-blocked, sitting; SM 1458), no bait 1454, premium 4303 and
         premium bait 4212 (only with the premium system on), level 4313,
         rod 1453, transformed or on a boat 1456, crafting or a store
         1638, in water 1455, no zone or water at the bob 1457.
       - The cast rolls its reel time in `[timeMin, timeMax]` and its
         wait in `[waitMin, waitMax]`, and the bob distance in
         `[min, max]` (the port used the minimums). It stops the player
         (`StopMove`), plays `sf_p_01` and sends SM 1461. The water zone
         at the bob is matched in 2D (new `ZoneData::zones_at_xy`).
       - `reelIn` sends `ExUserInfoFishing(false)` after every end, adds
         exp before the item, and sends SM 1452 on a lost bite.
       - Fixed: the end reasons were swapped. Java's `FishingEndReason` is
         LOSE 0, WIN 1, STOP 2; the port sent WIN as 0.
       - Fixed: `FishingBait.getRandom` returns nothing past a table that
         sums below 100; the port returned the last catch. Bait and catch
         chances and multipliers are now `f64`.
       - `FishingZone`: entering (with fishing allowed, or a GM) starts
         the 1.5 s `ExAutoFishAvailable` poll (new
         `ScheduledTask::FishingZonePoll`): YES while the player could
         start, nothing while fishing or unable, NO once out. Leaving
         sends NO. The port lit the button on rod, bait and level, which
         Java never checks there.
     - `isFishing` gates added: any skill (SM 1448), any item but the
       fishing shots 6535–6540 (SM 1471), mounting (SM 1470), movement
       (`isMovementDisabled`), and the fancy-rod exp branch of
       `addExpAndSp` (no Essence rod has the skill, so a fishing player's
       exp skips the vitality bonus). Sitting and mounting tested for a
       `FishingSession` component, which outlives the fishing; they now
       use the one `fishing::is_fishing`, which replaces nine copies.
     - Kept from Java: an idle player who cannot fish gets no poll packet;
       re-entering before the old poll notices the exit runs two chains.
     - Differences: `computeBaitZ`'s geodata height checks are skipped,
       as Java skips them without geodata.
   - 10b-3a. Done (E13.10b-3a, 2026-11-09).
     - `EnterWorld`'s delayed HWID checks, with `EnableHardwareInfo` on
       (False on this dist; the old note called it unread, which held for
       the previous chronicle only): 5 s after entering
       (`ScheduledTask::DelayedHwidCheck`), the fingerprint is the
       client's, else the last one seen behind the same route trace (new
       `World.trace_hwinfo`, Java's static `TRACE_HWINFO`), else the
       account's stored `HWID` variable. It is stored on the account
       (tab-joined, `HardwareInfo::to_stored`) and remembered. Then a
       HWID-banned fingerprint is kicked, `KickMissingHWID` kicks a player
       with none, and past `MaxPlayersPerHWID` online players on one MAC
       the newcomer is kicked. A limit above 0 forces `KickMissingHWID` on.
     - Fixed: `RequestHardWareInfo` was read in the old layout. Essence's
       has 16 skipped bytes after the DirectX fields, a byte core count,
       padding around the memory fields and a short `vgaVersion`, so a real
       client's fingerprint failed to parse. All 19 fields are kept now.
     - Dropped: the port's re-check of HWID bans and jails when the packet
       arrives. Java only stores the fingerprint there.
     - NoblessMaster `ItemId`/`ItemCount`: the fee is checked (SM 2961 and
       the `-4` page) and taken before the tiara. `RewardTiara`'s default is
       Java's false (the dist sets True).
     - Unreachable, documented: `BookmarkConsumeItemId` (Essence
       registers `EX_USER_BOOKMARK` with a null handler; the port now
       consumes it the same way), and the TrainingCamp duration and
       multipliers (nothing builds a `TrainingHolder`).
     - Unreachable, documented: the fortress function fees
       (`Fortress*FunctionFeeRatio`/`…Fee`). They are read only by
       `FortManager`'s bypasses, and its one Essence NPC, the Orc Fortress
       Gatekeeper 34146, has its first talk taken by the `GateKeeper`
       script, which shows the owning clan no page (`bypass.rs` notes this),
       so no `FortManager` bypass is ever offered.
   - 10b-4. Done (E13.10b-4, 2026-11-09), documentation only.
     - The VillageMaster `Subclass` command, its `SubClass*.htm` pages and
       `AltSubclassEverywhere` are unreachable in Java: the only entry
       buttons (`30109.htm`, `30685.htm`) are commented out, and bypass
       validation drops a command no page offered. Noted in `bypass.rs`.
   - 10b-5 grew into 10d: `OlympiadHideNames` hangs off the stadium zone
     and the match packets, and the port's match runtime (`olympiad::
     matches`, G25) is a simplification of Essence's. Java's
     `OlympiadStadiumZone` is not even loaded.
   - 10d, the olympiad match re-port: `OlympiadGameManager`,
     `OlympiadGameTask` (its state machine and countdowns),
     `AbstractOlympiadGame`/`OlympiadGameNormal`/`Classed`/`NonClassed`,
     `OlympiadStadium` (instances, doors, buffers), `OlympiadStadiumZone`
     (PvP flag, combat-zone messages, non-participant kick, pet unsummon,
     `ExOlympiadUserInfo`/`ExOlympiadMatchEnd`), `Participant`,
     `OlympiadAnnouncer`, and `OlympiadHideNames`' visible name, title and
     clan, `Player.getName` override and `ExCharInfo` rank.
     - Sub-batches, from a side-by-side read (scratch notes kept with the
       batch): 10d-1 stadiums (80, permanent template instances 147–150,
       per-zone spawns, `OlympiadStadiumZone` loaded), `Participant`
       snapshots and the `OlympiadGameTask` state machine with `getDelay`;
       10d-2 `startGame` (`checkDefaulted`, doors, buffers,
       `portPlayersToArena`, `removals`), olympiad mode/start/side/gameId,
       the start gate on attacks, olympiad death (no `doDie`), damage
       tracking; 10d-3 `validateWinner` (default, crash and normal
       branches, points SMs, tie loss, `olympiad_fights`,
       `ExOlympiadMatchResult`), `stopGame`/`cleanupGame`, disconnects;
       10d-4 zone/stadium packets (`ExOlympiadUserInfo`,
       `ExOlympiadSpelledInfo`, `ExOlympiadMatchEnd`, match list), the
       announcer, the delay notice, `endCompetition` waiting for running
       games. Hide-names stays documented dead (`OlympiadHideNames` False).
     - 10d-1. Done (E13.10d-1, 2026-11-09). The side-by-side read showed
       the planned sub-batches are one state machine, so 10d-1 took most of
       the old 10d-1/2/3 and part of 10d-4; the rest is re-cut below.
       - `OlympiadStadiumZone` loaded (`olympiad_stadium.xml`, spawns and
         `spectatorSpawn`s), and the zone sets the PvP flag
         (`updateZoneStatusForCharactersInside`).
       - 80 stadiums over the four zones (`i % 4`), each a permanent
         instance of its zone's template with the template's doors and
         two buffer NPCs; built on the manager's first sweep.
       - `OlympiadGameManager`: the 30 s sweep pairs the non-classed queue
         into idle stadiums once `NonClassedParticipants` are waiting,
         sends SM 1713 after ten short sweeps, and out of the window
         clears the queue and `_battleStarted` once every stadium is idle.
       - `OlympiadGameTask`: Begin through Cleanup with `getDelay` over
         Java's five countdown arrays and their SMs; `checkDefaulted`
         (dead, offline, inventory, weight, …: SMs 1494/1858 etc., a third
         of the points lost, no port); `portPlayersToArena` (side one at
         `spawns[0]`, two at `spawns[len/2]`, last location kept);
         `removals`; `makeCompetitionStart`; `checkBattleStatus` and
         `haveWinner`; `cleanEffects`; `playersStatusBack`;
         `portPlayersBack`.
       - `Participant` snapshots, `OlympiadFighter` (game id, mode, start,
         side, last location) replace the old in-competition set. Every
         `isInOlympiadMode` caller now reads `olympiad::in_match`.
       - `validateWinner`: default, crash and normal branches; the point
         SMs, `pointDiff` floored at 1 and capped, the tie's loss of
         `points / divider` on both sides; the win/loss rewards;
         `ExOlympiadMatchResult`, `ExOlympiadUserInfo`, `ExOlympiadMatchEnd`;
         `olympiad_fights` rows (`DbCommand::InsertOlympiadFight`, dropped
         from the persistence census' unported list).
       - Damage to an opponent in the same game is counted
         (`send_damage_message` → `add_damage`).
       - `endCompetition` waits on a started battle (`OlympiadCompEndWait`,
         one minute) before stopping the manager.
       - Observers: the match list uses Java's filter (game started, battle
         not finished) and an observer lands at a random spectator spawn in
         the stadium's instance.
       - Fixed: `THE_DUEL_HAS_ENDED_IN_A_TIE` is 1498 (it was 1952).
       - Kept from Java (in `matches.rs`): a defaulted player keeps the
         game id; a single default sends no result; a crash also notifies
         twice with no winner; the tie counts no draw; the result shows the
         recipient's own points; the zone update stops at the first
         observer; with no battle started, the window's end stops the
         manager before a sweep, so registrants stay queued.
       - Differences: the stadiums are built on the first sweep;
         `blockedInOlympiad` is not parsed (removals strip by
         `stayAfterDeath` only); `stopCubicsByOthers` cannot apply (no
         cubic giver is recorded).
     - 10d-2. Done (E13.10d-2, 2026-11-09).
       - Olympiad death (`PlayerStatus.reduceHp`): no `doDie`; the player
         is only marked dead and pending revive, attack and cast abort,
         summons idle. Both HP-damage paths take it. `onPlayerKill`
         returns for either side in olympiad mode.
       - The start gates: `isAutoAttackable` gets Java's party check (a
         party mate is never auto-attackable, ahead of the arena) and the
         olympiad arm (only the started opponent of the same game);
         `onForcedAttack`'s olympiad refusal; `castSkill` refuses a bad
         skill before the start (`ActionFailed`); a summon neither attacks
         (`canAttack`) nor casts a bad skill (`useMagic`) before it.
       - Damage from a summon, a shadow or a cubic counts for its owner
         (`notifyCompetitorDamage`). `Trap` and `Doppelganger` have the
         same line but the port spawns neither as an attacker.
       - A started fighter's vitals go to the stadium's observers and the
         other side (`OlympiadStadium.broadcastStatusUpdate`, riding the
         party vitals refresh, Java's same task).
       - `deleteMe` → `removeDisconnectedCompetitor`: a started game marks
         the side disconnected (it loses), and the noble leaves the queue.
       - `_lastLoc` is saved: a fighter's pre-port spot, or an observer's
         return spot (olympiad and `ObserverMode` alike), replaces the
         position in `storeCharBase`.
       - `Logout` and `RequestRestart` unregister a waiting noble.
       - `TradeRequest` refuses when either side is in olympiad mode.
       - Fixed: `Logout` no longer checks `canLogout` (Essence comments it
         out: "Protocol 338: You can exit game any time"); restart still
         does.
       - Kept from Java: `pendingRevive` stays set after `cleanEffects`
         clears dead, so the port back's `doRevive` does nothing.
       - Gaps found, not olympiad-specific, left for the red-test triage:
         `isAutoAttackable`'s duel and event arms (the port has no per-player
         duel state); the rest of `TradeRequest` (partner bot penalty,
         karma, range); servitor effect persistence
         (`SummonStoreSkillCooltime`, Java skips it in olympiad).
     - 10d-3. Done (E13.10d-3, 2026-11-09).
       - `OlympiadStadiumZone.onEnter`/`onExit`, edge-triggered off the
         stadium zone a player is listed in: PvP on and off; while the
         zone's task is in battle, the combat-zone messages, both
         fighters' rows on entry and `ExOlympiadMatchEnd` on exit. Anyone
         not fighting, observing or a GM is kicked to town with their
         servitors unsummoned (`KickPlayer`); the rest lose their pet.
       - `ExOlympiadSpelledInfo` (`broadcastSpelledInfo`) goes to a
         stadium's observers wherever the player's effect icons are
         refreshed. The four duplicate icon-refresh blocks (replace,
         dispel, continuous, ticks) became one `send_effect_icons`.
       - `updateZoneInfoForObservers` on `GAME_STARTED`, and the
         `OlympiadAnnouncer` (500 ms, from the window's opening when
         `AnnounceGames`): every Olympiad Manager shouts "arena N" once
         per ported game.
       - The `OlyManager` gates: `watchmatch` needs the window; `arenachange`
         needs a peace zone outside any instance, timed hunting zone or
         teleport (5183), not queued or fighting (1693), the window
         (1651) and no event.
       - `enterOlympiadObserverMode` in full: pet, servitors and cubics
         go, HIDE expires, the party is left, the player stands, the
         return spot is kept from the first entry only, the target clears.
       - Fixed: an observer was tagged with the stadium's instance but never
         joined it, so per-instance broadcasts (spelled info, zone status,
         observer refresh) missed them. Entering now goes through
         `setInstance` (leaving another stadium first), and leaving drops
         the membership. `leaveOlympiadObserverMode` now also clears the
         target and rebroadcasts the user info.
       - Gaps, left for the red-test triage: the olympiad enchant caps
         (`OlympiadWeapon/ArmorEnchantLimit`, -1 on the dist, config
         loaded): `getOlyEnchantLevel` and `calcEnchantedItemBonus` need
         an in-olympiad flag through `recalculate_stats` and
         `calc_max_hp`. The dualbox participant limit
         (`DualboxCheckMaxOlympiadParticipantsPerIP`, 0 on the dist):
         the port has no `AntiFeedManager` event registry.
         `ConditionPlayerCanEscape` on skills 55200-55299 is a legacy
         `<conditions>` skill gap.
   - 10b-7. Done (E13.10b-7, 2026-11-09). The duel re-port.
     - Per-player state is Java's: `StartingDuel` from creation, then
       `DuelRef { id, state }` (`DUELLING`/`DEAD`/`WINNER`/`INTERRUPTED`)
       from `startDuel` to `setInDuel(0)`. `isInDuel` no longer covers the
       countdown; `canDuel` refuses either with 2022 (`C1_IS_ALREADY_IN_A_DUEL`,
       the port had 2022 under another name).
     - The request is the shared request slot (`onTransactionRequest`,
       "on another task"), in Java's order: target, self, both `canDuel`
       (the target's reason sent bare), range, then the party branch
       (1937, 1942, 1928/1939). The answer reads the packet's party flag:
       accept messages 1929/1930/1933/1934, -1 is 3169, a party decline 1936.
     - `addDuel` refuses a PvP-flagged duellist with Java's message. The
       countdown: 3 s, the count-4 step (save every condition; port a party
       duel into an arena instance; wait 20 s, 1v1 too), then 3-2-1 with SM
       1945 and the start: teams blue/red, the bars both ways, ready/start,
       `B04_S01`, the instance doors open, and a check every second.
     - `checkEndDuelCondition` in full: offline, surrender, timeout, a
       `WINNER` (with `stopFighting`), and for a 1v1 an interruption, 1600
       apart, a PvP flag (message), or a PvP/peace/siege/no-PvP zone. A
       decision kneels the loser, destroys the arena instance and ends 5 s
       later; a cancel ends at once with `stopFighting` and no restore.
     - Damage: a `DEAD`/`WINNER` duellist takes none; a blow from outside the
       duel interrupts it, and so does a duellist striking an NPC or a summon
       outside their duel. A lethal blow on any duellist, from anyone, leaves
       1 HP: skills off, regeneration stopped, the attacker idle with
       `ActionFailed`, `onPlayerDefeat`. Surrender only marks the sides; the
       next check ends it.
     - The other arms: `isAutoAttackable` (a same-duel `DUELLING` target,
       ahead of the party check), `updatePvPStatus(target)`, `onPlayerKill`,
       the duel bar to the other side on a vitals change, party removal and
       disband (`onRemoveFromParty`), `setLeader` refusing a duellist, and
       the buy store and recipe shop gates (the recipe shop read a live swing
       instead of the attack stance).
     - The arena spawns come from the `OlympiadStadiumZone` whose instance is
       the rolled template, not one fixed pair.
     - Kept from Java: listed in `combat/duel.rs`'s header. The notable one:
       team B's spawn is `Rnd.get(size / 2, size)`, inclusive, so one party
       duel in four throws in Java with team A ported and the countdown dead;
       the port stops the same way.
     - Moved: the olympiad's private `set_idle` is `intent::set_intention_idle`,
       shared with the duel; the stadium test fixture is in `tests/mod.rs`.
     - Found, left for the red-test triage: `SetPrivateStoreListSell` is
       short of Java (no combat/duel gate, no NO_STORE check, no sit);
       the duel bar goes out on any vitals refresh, not only HP/CP.
     - Next: 10b-8, `Player.sendInfo`.
   - 10b-8. Done (E13.10b-8, 2026-11-09). `Player.sendInfo` in full.
     - After the CharInfo, in Java's order: `GetOnVehicle` for a boat rider;
       the viewer's `RelationChanged` (`SEND_MULTI`, the subject plus its pet
       and servitors, hidden ones left out, summons carrying the owner's
       reputation and flag, attackable `!PEACE || !NO_PVP`); the reverse one
       to the subject (the viewer's row, attackable `!viewer PEACE`, and the
       subject's own summons when the viewer has a summon, as Java reads
       `this`'s); the store message by type (sell, package sell, buy,
       manufacture); the CharInfo again when transformed.
     - The buff shop saves its title and the packaged flag on its sell list
       (an empty `PrivateStore`, dropped on stop) so a later arrival reads it.
     - Difference: Java's boat branch also `setXYZ`s the rider to the boat;
       the port keeps the rider's position on its own boat tick.
     - Next: 10e, the zone-file census.
   - 10e. Done (E13.10e, 2026-11-09). The zone-file census.
     - `ZoneManager.load`: the loader walks every `.xml` in `data/zones`
       (sorted by name) instead of a hand list, skips a
       `<list enabled="false">` whole, and files each zone by its own `type=`
       alone; a zone with no type, or a type with no class, is skipped with
       Java's warning. 2648 zones, Java's count less the 148 `RespawnZone`s,
       which `map_region.rs` loads itself.
     - Now loaded: `ssq.xml` (30 no-restart, 10 mother trees, 6 peace),
       `krateis_cube.xml` (3 each of peace, arena, no-restart),
       `ctf_event_zone.xml` (2 arenas), `fortress_hall.xml`'s 21 `FortZone`s
       (`ZoneId.FORT`, shown on the admin zone page; forts 101–121 have no
       row in this datapack, so the fort-function regen never applies, and
       the bookmark gate is null-handled), and `custom_script.xml`'s
       `GainakSiege` (a `SiegeZone` with no residence, never active).
     - No longer loaded: `custom_no_store.xml` (`enabled="false"`, the port
       had its 12 zones refusing shops); `territory_war_teleport.xml` and
       `territory_war_hall.xml` stay out the same way. `CleftZone` and
       `SSQZone` appear only inside comments.
     - `isInsideZone(SIEGE)` is Java's: `SiegeZone.onEnter` sets SIEGE and
       PVP only while the siege runs. The port read SIEGE off zone geometry,
       so an idle castle battlefield made deaths penalty-free, refused PC
       café points, the board, TvT and the revenge teleports; PVP now also
       covers an active castle siege zone (the 10b-6a note).
     - The zone tests carried the Salvation counts; they assert this
       datapack's census now.
     - Next: 10c.
   - 10c. The server-packet census (2026-11-09). Java sends 706 opcodes
     (a `serverpackets` class referenced outside its package); the port
     writes 664, matched by opcode value. Of the rest:
     - 10c-1, pets (`Summon`/`Pet`): `PetStatusUpdate`, `PetInventoryUpdate`,
       `PetDelete`, `ExPetInfo`, `ExPartyPetWindowAdd`/`Update`/`Delete`.
     - 10c-2, `EffectList`: `PartySpelled`, `ShortBuffStatusUpdate`.
     - 10c-3, `Player`: `ExDieInfo`, `ExUserViewInfoParameter`,
       `ExUserInfoAddPDefend`/`MDefend`, `ExChatBackGroundSettingNotification`,
       `ExNewSkillToLearnByLevelUp` (`PlayableStat`).
     - 10c-4, `Npc`: `NpcInfoAbnormalVisualEffect`, `ServerObjectInfo`
       (also `WaterZone`, `Creature`), `ExShowChannelingEffect`.
     - 10c-5, the rest that is reachable: `ExPrivateStoreBuyingResult`/
       `SellingResult` (`TradeList`), `ExSubPledgeSkillAdd`,
       `ExShowCreatePledge`, `ExNeedToChangeName`, `AgitDecoInfo`,
       `ServerClose` (the port drops the session silently), `VehicleStarted`,
       `ChairSit` (117 type-1 static objects ship).
     - 10c-6, reachability to settle: the airships (`AirShipManager` loads,
       7 packets), `ShowXMasSeal` (no item names `SpecialXMas`),
       `ShopPreviewList` (no html links `Wear`), `ExBalthusEventJackpotUser`.
       Already documented unreachable: `ExAlchemySkillList`,
       `ExShowUpgradeSystemNormal` (GameAssistant).
     - Planned elsewhere: the commission's 8 (item 5), the attribute
       packets and `ApplyVariationOption` (item 4), `ExMentorAdd` (item 6).
     - Next: 10c-1, the pet packets.
   - 10c-1a. Done (E13.10c-1a, 2026-11-09). The summon status packets.
     - `Summon.updateAndBroadcastStatus(value)`: `PetSummonInfo` and
       `PetStatusUpdate` (fed pair or lifetime, level, the exp band from the
       pet's species or `ExperienceData`) to the owner, the summon's info to
       everyone else, `ExPartyPetWindowUpdate` to the party. Run by
       `broadcastStatusUpdate` on the summon HP paths (damage, heal, regen),
       by the old servitor refresh, and by the pet's gear change.
     - A pet seen by another player is `ExPetInfo`, a servitor `SummonInfo`;
       one builder serves the spawn broadcast and `sendInfo` (value 0).
     - `onSpawn`: `updateAndBroadcastStatus(0)` with the animation still on,
       then the pet's own packets, then `ExPartyPetWindowAdd`. `PetSummonInfo`
       writes 0 for a dead summon.
     - `unSummon`/`deleteMe`: `PetDelete` and `ExPartyPetWindowDelete`, from
       the NPC despawn so every removal sends them (an extra servitor now
       despawns before it leaves its owner's list).
     - The party: a newcomer gets every member's summon windows, and its own
       summons go to the whole party (so twice to itself, as in Java); a
       leaver's pet window is deleted for the party, each servitor's only for
       the leaver, as Java writes it.
     - Next: 10c-1b, `PetInventoryUpdate` (`Pet.destroyItem`,
       `destroyItemByItemId`, `transferItem`, `useEquippableItem` →
       `sendInventoryUpdate`'s update, `PetItemList`, `PetSummonInfo`).
   - 10c-1b. Done (E13.10c-1b, 2026-11-09). `PetInventoryUpdate` (0xB4).
     - The writer shares `AbstractInventoryUpdate`'s body with the owner's
       `InventoryUpdate`.
     - `Pet.destroyItem` (the food tick and hand feeding): the pet's update
       alone.
     - `Summon.sendInventoryUpdate` (`transferItem`, `useEquippableItem`):
       the update, `PetItemList`, then `PetSummonInfo`.
     - `GetItemFromPet`: when the owner already holds a stack, the pet's side
       comes first and the owner's Modified line after; otherwise the
       owner's Added line comes first. Java's closing `PetItemList` is kept.
     - `ExPetEquipItem`: the owner's update for the line it loses, the pet's
       update for every line `equipItemAndRecord` changed, then
       `sendInfos`' second `PetSummonInfo`. `ExPetUnequipItem`: the owner's
       Added line, then the pet's removal, then `sendInfos`.
     - Next: 10c-1c, Essence's `Pet.doPickupItem` (the item goes to the
       owner, or to party distribution under a non-finders-keepers loot
       rule; the Guardian messages, the owner's capacity check, herbs
       through the item handler, the cursed-weapon refusal). The port still
       drops it in the pet's bag.
   - 10c-1c. Done (E13.10c-1c, 2026-11-09). Picking up, for the player and
     the pet.
     - `DropProtection`: `protect(creature)` holds a ground item for that
       creature or its party for 15 s, separately from the loot owner.
       `Npc.dropItem` sets it on every NPC ground drop (death drops for the
       looter, the fake player's, quest and event drops), and so does the
       over-capacity drop below. `tryPickUp` gates both pickups; the pet asks
       with its owner.
     - `Item.pickupMe` is one routine: the `MaintainEnchantment` multisell
       closes, `GetItem` from the picker, a mercenary ticket's posting is
       undone (row matched by npc id and the ticket's position), the item
       leaves the world, a player's pickup reaches the scripts. The cursed
       weapon and fake player paths use it instead of their own copies.
     - `Player.doPickupItem` in Java's order: alike-dead, the open trade
       (149), `ActionFailed` and `StopMove`, drop protection (56), the room
       check while finders keepers or solo (129), invulnerable non-GM (56),
       the loot owner, the combat flag. Then a herb is used on the spot, a
       cursed weapon or combat flag activates, a weapon or armour is
       announced to onlookers ("Attention", 1533/1534), and the item goes
       through the party's distribution, `addAdena`, or `addItem`.
     - `Player.addItem(Item)`: Java's "obtained" lines (count, then enchant),
       and the over-capacity drop (within 25, protected, "You have dropped").
       `Player.addAdena`: the `MaxAdena` cap, its failure and limit lines,
       the item list when the add created the line.
     - `Party.getActualLooter`: random and by-turn members must have room for
       the item (`validateCapacityByItemId`) and stand within `AltPartyRange`
       of the dead NPC in 3D with collision radii; `distributeAdena` hands out
       the remainder from a random member. The auto-loot path, the sweep's
       looter (the old `spoil_looter` copy is gone) and the new
       `distributeItem(player, Item)` share them.
     - `PlayerInventory.validateCapacity(slots, questItem)` with Java's
       precedence quirk, `validateCapacity(Item)` and
       `validateCapacityByItemId`.
     - `ItemSkillsTemplate.onItemUse` for a picked-up herb, by a player or a
       pet: condition, reuse, disabled, casting, "Your guardian is using"
       for a pet, `triggerCast`. Kept from Java: a pet refuses an untradable
       herb with 544 and the herb is destroyed anyway; a consuming herb
       fails its destroy with 351.
     - `Pet.doPickupItem` (Essence): the cursed-weapon refusal, drop
       protection and loot owner asked with the owner, the owner's room
       (545), the Guardian lines (1020-1023), then the owner's party
       distribution under a non-finders-keepers rule or the owner's
       inventory, and the unchanged `PetItemList` (kept from Java). A herb is
       used by the pet, then `broadcastStatusUpdate`.
     - `RequestGiveItemToPet` in Java's order: item request, karma, store
       ("You cannot give items while trading."), the overcount punishment,
       augmented, hero/undroppable/undestroyable/untradable (544), dead pet
       (590), the pet's slots (545, `MaximumSlotsForPet`, herbs need none),
       the pet's weight (546), then `checkItemManipulation`'s silent
       refusals. The item moves by object id. `Creature.getMaxLoad` now
       covers a pet (CON from its template).
     - One `is_pet` replaces two private copies.
     - Next: 10c-1d, `Player.addItem(itemId)` — the auto-loot herbs
       (`triggerCast` instead of the bag), the SWEEP/QUEST message variants,
       the sweep's party path (`distributeItem(…, spoil = true, …)` with the
       sweeper lines and the adena split).
   - 10c-1d. Done (E13.10c-1d, 2026-11-09). Auto-loot and the sweep.
     - `Player.doAutoLoot` replaces the old auto-loot give: through the party
       unless the item is a herb, `addAdena` for adena (SM 52, the item list
       when the line is new), `addItem(LOOT)` for the rest.
     - `Player.addItem(itemId)`: the message table (SWEEP/QUEST take 29 and
       54, an enchanted stack 13675, otherwise 29 and 30; a herb's line is
       skipped while casting); a herb's skills `triggerCast` on the player,
       then `broadcastInfo`, and it is never kept; the over-capacity drop,
       unprotected. Not ported: the cursed-weapon activation (no cursed
       weapon arrives by id).
     - `Party.distributeItem(…, spoil, target)`: spoil goes to the actual
       looter under the `*_INCLUDING_SPOIL` rules only, through
       `addItem(SWEEP)`, with the sweeper lines (608/609) to the rest; spoil
       adena is split. The Sweeper effect uses it in a party and
       `addItem(SWEEP)` alone.
   - 10c-2. Done (E13.10c-2, 2026-11-09). The rest of `updateEffectIcons`.
     - `PartySpelled` (0xF4): a player's row goes to the party (the player
       included) only in a party; a summon's goes to the owner's party, or
       to the owner alone (type 2 servitor, 1 pet). Toggles, healing potions
       and rows hidden by `isDisplayedForEffected` are left out. The summon
       row rides `broadcast_target_buffs`, which every summon buff change
       already calls.
     - `ShortBuffStatusUpdate` (0xFA): an `HP_RECOVER` buff fills the
       potion slot and is kept off `AbnormalStatusUpdate`,
       `PartySpelled` and `ExOlympiadSpelledInfo`. `EffectList._shortBuff`
       is the `ShortBuff` component. Differs from Java: the
       `RESET_SHORT_BUFF` goes out on the icon refresh that follows the
       removal, not at the removal itself.
     - `ActiveBuff` gains `toggle` and `aura` (stamped from the skill).
       `AbnormalStatusUpdate` writes `writeOptionalInt(-1)` for both;
       `ExOlympiadSpelledInfo` and `ExAbnormalStatusUpdateFromTarget` write
       `-1` for an aura. The target window now keeps Java's filter (every
       non-toggle info, no `isDisplayedForEffected` gate). The permanent
       sentinel no longer underflows into a garbage time there.
     - `writeOptionalInt` is `PacketWriter::write_optional_int`; the
       private copy in `enter_world` and the inline one in the olympiad
       packet are gone. `BuffInfo.getTime()` is `ActiveBuff::time`.
   - 10c-3a. Done (E13.10c-3a, 2026-11-09). The death window, the level-up
     skill hint and the chat background.
     - `Player._lastDamageTaken` is the `LastDamageTaken` component:
       `addDamageTaken` runs in `reduceCurrentHp`'s player branch after the
       cap and before the line-of-sight zeroing (which moved out of
       `damage_taken` to keep that order), skips self-damage, keeps 20.
       `DamageTakenType`: DoT 8, reflect 14, skill 4, plain 1. The attacker
       is captured at the hit (an NPC by template id; a player or summon by
       name and the owner's clan name) — Java reads the live creature when
       the packet is written.
     - `ExDieInfo` (0xFE:0x221) after the XP penalty in `doDie`, with
       `onDieDropItem`'s `droppedItems` (it now returns id, enchant,
       count). The log is cleared by `doRevive` and, as in Java, at the
       stance end only for a player with a summon out.
     - `ExNewSkillToLearnByLevelUp` (0xFE:0x100) on a level gain when
       `hasAvailableSkills` (complete class tree, no Divine Inspiration,
       autoGet or learnedByFS, the next level of a known skill or level 1
       of an unknown one).
     - `restoreChatBackground` at enter world: `ExChatBackgroundList`
       (under `EX_CHARACTER_STYLE_LIST`) and
       `ExChatBackGroundSettingNotification` (under
       `EX_CHARACTER_STYLE_USE_ITEM`) from the four `PlayerVariables`.
       Kept from Java: `ExChatBackgroundSetting` is not registered, so the
       variables are never set and both packets go out empty.
   - 10c-3b. Done (E13.10c-3b, 2026-11-09). `ExUserViewInfoParameter`.
     - `user_view_info::values`: the 196 rows in Java's order, generated
       from the Java source, under Java's literal count of 185. Kept from
       Java: `(int) (getValue(stat, 100) - 100) * 100` truncates before the
       multiply; traits are truncated before scaling (a 1.3 attack trait
       shows 0); the ruby/sapphire bonus is truncated before `* 1000`;
       Silence Resistance reads SLEEP; the "running" regen rows read the
       run flag, not movement.
     - `Player.updateUserInfo` is `player_info::update_user_info` (UserInfo
       plus the sheet); `broadcast_user_info` sends the sheet after its
       UserInfo. Switched to it: `addExpAndSp`'s refresh, the status bonus
       set/reset, the reco/vote paths (whose private copy is gone), the
       attribute removal and the admin vital setters. The raw `UserInfo`
       sites (henna, class points, elemental spirits, vitality, the stat
       recalculation refreshes) stay raw, as in Java.
     - `TraitType` gains ANOMALY, SUPPRESSION, IMPRISON, FEAR, SILENCE and
       INFECTION (resistance group). They parsed as `Other` (weapon group)
       before, so resistances to them never applied.
     - `reuse_type_value` / `mp_consume_type_value` are Java's
       `getReuseTypeValue` / `getMpConsumeTypeValue`.
     - Next: 10c-3c, `ExUserInfoAddP/MDefend`: the per-slot
       `ArmorBonusPhysical/MagicalDefence` maps they read.
   - 10c-3c. Done (E13.10c-3c, 2026-11-09). `ExUserInfoAddPDefend` /
     `ExUserInfoAddMDefend` and the effects behind them.
     - `ArmorBonusPhysicalDefence` / `ArmorBonusMagicalDefence` parse with
       their `<slot>` as `PumpGate::ArmorBonus(ArmorBonusSlot)`; an unknown
       slot drops the effect. `canPump` = the slot is worn.
     - Each rebuild refills `StatModifiers.physical/magical_defence_types`
       (Java's `ArmorPhysical/MagicalDefenceType` ordinals) with the pumped
       `(int)` amounts. Physical then runs the ordinary stat pump; magical
       merges `amount × equipped count` instead, as in Java.
     - `updateUserInfo` / `broadcastUserInfo` send UserInfo, the sheet,
       AddP and AddM. The stat pump sends AddP and/or AddM when its types
       changed (`CreatureStat.recalculateStats`' tail), tracked in
       `DefenceTypesSeen`.
     - Tests: `armor_bonus_tests.rs` (dist skills 50723 and 50724); the
       buff test now expects AddP/AddM after the sheet.
     - Next: 10c-4, `NpcInfoAbnormalVisualEffect`, `ServerObjectInfo`,
       `ExShowChannelingEffect`.
   - 10c-4. Done (E13.10c-4, 2026-11-09). `NpcInfoAbnormalVisualEffect`.
     - `npc::update_abnormal_visual_effects` is `Npc.updateAbnormalVisualEffects`:
       a fake player's `FakePlayerInfo` (with its store sign), else the 0x4B
       packet (object, transform display id 0, visuals, team effect last).
     - `npc::on_effect_list_update` runs after an NPC buff lands
       (`apply_buff_to_npc`) or leaves (the NPC branch of the expiry). Kept
       from Java's `updateEffectList(true)`: one send per remaining buff with
       visuals, plus one when the set changed. Summons are left to their own
       info packet.
     - `//ave_abnormal` and friends on an NPC send the new packet instead of a
       full `NpcInfo`; on a summon, its summon info.
     - `team_of` / `team_ave` came out of `npc_info` so both packets share them.
     - Not ported, unreachable in Java:
       - `ServerObjectInfo`: sent when an NPC's `getRunSpeed() == 0`, but
         `SpeedFinalizer` floors it at 1.
       - `ExShowChannelingEffect`: `Npc.sendChannelingEffect` has no callers
         in the core or the scripts.
     - Test: `abnormal_tests/visuals.rs`,
       `a_mob_s_visual_change_reaches_its_watchers`.
     - Next: 10c-5, store results, `ExSubPledgeSkillAdd`,
       `ExShowCreatePledge`, `ExNeedToChangeName`, `AgitDecoInfo`,
       `ServerClose`, `VehicleStarted`, `ChairSit`.
   - 10c-5a. Done (E13.10c-5a, 2026-11-09). The private store results.
     - Each traded line now sends Java's two messages:
       - Stackable items: `C1_PURCHASED_S3_S2_S` (380) and
         `YOU_HAVE_PURCHASED_S3_S2_S_FROM_C1` (561).
       - Other items: `C1_PURCHASED_S2` (378) and
         `YOU_HAVE_PURCHASED_S2_FROM_C1` (559).
       - The port sent neither before.
     - The store owner also gets one result packet per line: the requested
       object id, the count and the other party's name.
       - `ExPrivateStoreSellingResult` (0xFE:0x1C9) for a sell store.
       - `ExPrivateStoreBuyingResult` (0xFE:0x1C8) for a buy store.
     - Kept from Java: in a buy store the owner is the buyer, so the two
       messages swap sides.
     - The name is the plain name; `getVisibleName`'s Olympiad masking is not
       ported, as in chat.
     - Tests: the two store tests in `items_tests/trade.rs` assert the
       messages and the result.
     - Next: 10c-5b, `ExSubPledgeSkillAdd`, `ExShowCreatePledge`,
       `ExNeedToChangeName`.
   - 10c-5b. Done (E13.10c-5b, 2026-11-09). `ExShowCreatePledge`.
     - The ClanMaster's `create_clan` link (9000-01) now does what Essence's
       `VillageMaster` does: it sends `ExShowCreatePledge` (0xFE:0x1F0), and
       the client's dialog answers with `RequestCreatePledge`. The port had
       kept the older name-in-bypass form (`create_clan <name>`), which no
       Essence html sends. Its parser, `handle_create_clan`, is gone.
     - `ExNeedToChangeName`: no sender in the core or the scripts, so
       unreachable.
     - Tests: the clan-creation tests now send `RequestCreatePledge`, and the
       verb-case test checks for the dialog packet.
     - Next: 10c-5c, the squad skills behind `ExSubPledgeSkillAdd`. A clan
       that owns a castle or fort can learn `subPledgeSkillTree` (18 rows) for
       the main clan (sub type 0), via `RequestAcquireSkillInfo` /
       `RequestAcquireSkill` SUBPLEDGE. The port skipped these as a CT2.5-only
       tree.
   - 10c-5c. Done (E13.10c-5c, 2026-11-09). The squad skills.
     - Storage:
       - `Clan.sub_pledge_skills` is Java's `_subPledgeSkills` (sub type 0),
         and `SubPledge.skills` holds each unit's set.
       - `restoreSkills` files `clan_skills` rows by `sub_pledge_id`: -2 for
         the clan's own skills, 0 for the main clan's squad skills, anything
         else for that unit (rows of a missing unit are skipped). The port had
         merged 0 into the clan's own set.
       - `SaveClanSkill` carries the sub type. Kept from Java: re-leveling a
         known skill runs `UPDATE … WHERE skill_id AND clan_id`, which changes
         that skill's rows under every sub type.
     - Learning (`RequestAcquireSkill` SUBPLEDGE, which now reads `subType`):
       - Requires a squad-tree entry and a leader with `MEMBER_FAME`
         (`CL_MEMBER_FAME`, bit 9) whose clan owns a castle or a fort.
       - Java's checks, in order: `isLearnableSubPledgeSkill` (never the
         academy; a unit the clan lacks is refused, where Java throws), with
         SM 2219 on failure; then the reputation cost (SM 1852); then the items.
       - Kept from Java: a missing item re-opens the *pledge* list.
       - On success: `Clan.addNewSkill(skill, subType)`, then `PledgeSkillList`
         to every online member, `AcquireSkillDone`, and
         `showSubUnitSkillList` (SM 750 when nothing is left).
     - `addNewSkill(skill, subType)` gives online members of that pledge type
       the skill with no class gate, plus `ExSubPledgeSkillAdd` (0xFE:0x77),
       SM 1788 and their skill list.
     - `RequestAcquireSkillInfo` SUBPLEDGE answers `AcquireSkillInfo` type 3
       with the required items always listed.
     - `ExAcquirableSkillListByClass` writes SUBPLEDGE's extra short.
     - `PledgeSkillList` writes its squad section (sub type, id, level). Its
       four builders are now one, `pledge_skill_list_packet`.
     - On login, a pledge-type-0 member gets the main clan's squad set through
       the squad tree's social-class gate, and a unit member gets the unit's
       set ungated.
     - Not ported: `Clan.skillsStatus`, which disables every clan skill while
       reputation is negative. The port has it for no clan skill; it is a
       gap for its own batch.
     - Test: `clans_tests/skills.rs`,
       `squad_skills_are_learned_for_the_main_clan`.
     - Next: 10c-5d, `AgitDecoInfo`, `ServerClose`, `VehicleStarted`,
       `ChairSit`.
   - 10c-5d. Done (E13.10c-5d, 2026-11-09). `ChairSit` and `ServerClose`.
     - `ChairSit` (0xED: player id, static object id), from `useSit`: a
       standing, unmounted player whose target is a type-1 static object (a
       throne) within `INTERACTION_DISTANCE` 150 (2D) gets `ChairSit`, sits
       down, then `ChairSit` goes to the region. Kept from Java: the player's
       broadcast includes the player, who so receives it twice. The module
       no longer lists the chair as unported.
     - `ServerClose` (0x20, no body), at Java's three sites:
       - Shutdown `disconnectAllCharacters`
         (`storeAndDeleteWith(ServerClose)`): `save_all_players` sends it to
         each online player's client before the store.
       - `CharacterSelect`'s ban and negative access level refusals
         (`client.close(ServerClose)`): sent before the session drops.
       - `OfflineTraderTable.enteredOfflineMode`: replaces the `LogOutOk`
         the port sent.
     - Tests: `object_click_tests.rs`, `sitting_on_a_targeted_throne`;
       ServerClose asserts added to `shutdown_saves_all_online_players`,
       `character_select_refuses_a_banned_character` and
       `a_logout_with_a_store_open_leaves_the_shop_behind`.
     - Next: 10c-5e, `AgitDecoInfo` (`ResidenceFunction`, the
       ClanHallManager script) and `VehicleStarted` (Boat/BoatAI), then
       10c-6.
   - 10c-5e. Done (E13.10c-5e, 2026-11-09). `AgitDecoInfo`.
     - `agit_deco_info` (0xFD): hall id, then one byte per decoration slot
       graded from the level of the hall's active function of that type and
       the hall grade, exactly as Java's ladder. Kept from Java:
       - Carpet/statue writes its byte twice.
       - Crystal is always 0.
       - ITEM feeds both the magic curtain and the trailing "item create"
         slot, and its `(GRADE_NONE && lv < 2) || lv < 3` test is just
         `lv < 3`.
       - OUTERFLAG has no function in `ResidenceFunctions.xml`, so the flag
         slot is always 0.
     - Sent at Java's three sites:
       - `ClanHallManager.onCreatureSee`: the script now registers its
         managers for creature-see; a player coming into a manager's sight
         gets its hall's info, owned or not.
       - `updateVisualEffects` after a successful `setFunction` or
         `removeFunction remove`: to every player the manager's regions see.
       - `ResidenceFunction.onFunctionExpiration` when `reactivate` fails
         (no template, or the warehouse can't pay): to the owning clan's
         online members, after the removal.
     - `VehicleStarted`: unreachable. Essence creates no boats (nothing calls
       `BoatManager.getNewBoat`), so `BoatAI` and `Boat.stopMove` never run.
       The port's boat machinery likewise has no route registered.
     - Tests: `clan_hall_tests.rs`, `agit_deco_info_grades_the_fireplace`,
       `the_hall_decorations_follow_its_functions`.
     - Next: 10c-6, the reachability checks (airships, `ShowXMasSeal`,
       `ShopPreviewList`, `ExBalthusEventJackpotUser`).
   - 10c-6. Done (E13.10c-6, 2026-11-09), documentation only. The census
     closes. Re-run, it lists 32 of Java's 706 sent opcodes as unwritten
     (it was 53); the port writes 685. Each of the 32 is accounted for:
     - Written, but in a form the census does not match (raw opcode
       literals): `InventoryUpdate` (0x21, `inventory_update_changes`),
       `ExUserInfoAddPDefend`/`MDefend` (`ex_user_info_add_defend`).
     - Unreachable on this dist, settled here:
       - The airships (`ExAirShipInfo`, `ExGetOn`/`OffAirShip`,
         `ExMoveToLocationAirShip`, `ExStopMoveAirShip`,
         `ExMoveToLocationInAirShip`, `ExAirShipTeleportList`): nothing calls
         `AirShipManager.getNewAirShip`, so no airship exists. Only
         `AirshipAction` and the move requests reach the manager, and both
         need the player aboard one.
       - `ShowXMasSeal`: no item names the `SpecialXMas` handler.
       - `ShopPreviewList`: no html links the `Wear` bypass.
       - `ExBalthusEventJackpotUser`: sent only when the hourly roll has
         winners, and nothing adds a participant (see `events::balthus`).
     - Unreachable, settled in earlier batches:
       - `ServerObjectInfo`, `ExShowChannelingEffect` (10c-4),
         `ExNeedToChangeName` (10c-5b), `VehicleStarted` (10c-5e).
       - The commission's 8 (3p: no `CommissionManager` NPC).
       - `ExAttributeEnchantResult`, `ExChooseInventoryAttributeItem`,
         `ExChangeAttributeItemList` (3k/3l: no item uses the
         `EnchantAttribute` or `ChangeAttributeCrystal` handlers, and
         `RequestExEnchantItemAttribute` returns at once).
       - `ApplyVariationOption` (3af: no `VariationRequest` ever exists).
       - `ExMentorAdd` (3r: `ConfirmMenteeAdd.validate` is false).
       - `ExAlchemySkillList`, `ExShowUpgradeSystemNormal` (GameAssistant).
     - Next: 10f, `Clan.skillsStatus` (clan skills off while reputation is
       negative), the gap 10c-5c found; then 10g, the red-test triage.
   - 10f. Done (E13.10f, 2026-11-09). `Clan.skillsStatus`.
     - `skills_status(clan, member, disable)`: `disableSkill(skill, -1)` or
       `enableSkill(skill, false)` (the new `reuse::enable_skill`, which lifts
       the lock and leaves any reuse timestamp) on every clan skill, plus
       the squad skills of the member's pledge type (the main clan's set for
       type 0, the unit's otherwise). The lock blocks casting only; passive
       stats stay, as in Java.
     - `setReputationScore`'s zero crossing, in `add_clan_reputation` (every
       reputation change but the sub-unit fee, which its own check keeps from
       going below 0): from >= 0 to < 0, SM 1789 to the online members and
       their skills locked; from < 0 to >= 0, SM 1862 and unlocked. Both run
       before the score is stored, as in Java.
     - `addSkillEffects` on login: a negative score locks the member's clan
       skills. Kept from Java: a unit member whose unit no longer exists
       returns before that check.
     - `SkillList`'s disabled byte: `isClanSkill()` (the pledge or squad
       tree holds the id and level) while the clan's reputation is below 0.
       It was always 0.
     - Test: `clans_tests/skills.rs`,
       `negative_reputation_disables_the_clan_skills`.
     - Next: 10g, the red-test triage.
   - 10g. The red-test triage. The suite's ~189 baseline failures are
     mostly tests written against Interlude or Salvation data. Each batch
     takes a few modules: a failure from old data is re-based on the
     Essence dist (values worked out from the data and Java's formulas,
     not copied from the port's output), and a real port bug is fixed.
   - 10g-1. Done (E13.10g-1, 2026-11-09). `ensoul_tests`,
     `skills_tests::passives`.
     - Bug fixed: `initial_skills` (character creation) gave every autoGet
       entry of the class tree at every level, so a new Human Mystic got
       Glorious Warrior 45471 at all twelve levels (getLevel 86–97). Now
       Java's `getAvailableSkills(newChar, playerClass, false, true)`:
       the entries the new character's level reaches, at skill level 1,
       autoGet or not; forgotten-scroll entries, `<removeSkill>` ids, Divine
       Inspiration (unless `AutoLearnDivineInspiration`) and levels past the
       skill's highest are left out.
     - Found, queued: `CharacterCreate`'s `STARTING_LEVEL` and `STARTING_SP`
       are read from `Player.ini` but not applied (1 and 0 on this dist).
     - `ensoul_tests` re-based on the Essence crystals: Aden's Soul Crystal
       Lv. 1 (95783, Physical Attack 1201 / Mana Boost 1151 / Health Boost
       1101, adena fees 11000/22000, removal 11000) and Hardin's Lv. 1 Rare
       (95803, Physical Abilities 1851, 2 B-grade gemstones). The Arcana Mace
       has two regular slots here; the slot-count drop is shown on the
       slotless Short Sword. Extraction without the fee is Java's refusal
       (`INCORRECT_ITEM_COUNT` and a failed result), now that every crystal
       has a removal fee.
     - `passives` re-based: Expand Inventory 3 is +30; Inner Rhythm's
       bucket is checked on Song of Meditation (363, `isMagic 3`, 60 MP);
       Final Frenzy's gate is 60 %; Spellcraft is +10 % (366); Shield
       Mastery 4 is +50 % sDef and +40 % rate; the level-1 mystic panel
       uses the Essence starting skills, with P. Atk. worked out by hand
       (5 × 0.63 × 0.9 + Weapon Mastery's 1.5 = 4.335).
   - 10g-2. Done (E13.10g-2, 2026-11-09). `armor_set_tests`, re-based on
     the 51 Essence sets. Mithril (set 1) is `minimumPieces 2` here: two
     pieces give 3006 and 3502 at level 1, the third raises 3502 to level
     2, and the enchant skill is 13339 at levels 1–5 for +6 to +10 on all
     three pieces. The flat-stat test moved to Elven Mithril (set 15,
     INT −1 / WIT +1). The port already followed Java; only the data
     changed.
   - 10g-3. Done (E13.10g-3, 2026-11-09). `cursed_weapon_tests`,
     `instance_script_tests`.
     - Cursed weapons: Essence ships `CursedWeapons.xml` (Zariche 8190,
       Akamanah 8689) and `AllowCursedWeapons = False`, but no item templates
       for either sword. Java would fail on `activate` too. The tests add the
       two templates a server enabling the feature would need (Claymore's
       stats, the weapon's own skill), and Short Sword replaces Squire's
       Sword. Transform 301 grants no skills here, so the offline restore
       drops only the weapon skill. The paperdoll reader in the test was
       corrected for the 8-byte `ExUserInfoEquipSlot` mask.
     - Instances: Labyrinth of Belis (178) is not in Essence. The level gate
       and duration clock run on the Training Zone (228, level 76, 60
       minutes); `empty="0"` and the respawn line (Hermin, 60 s) on the
       Additional Services Lab (190); the door copies on Kelbim's Fortress
       (1020, six doors, all `close`). No Essence instance opens a door by
       default.
   - 10g-4. Done (E13.10g-4, 2026-11-09). Skill-tree item groups and
     `RequestAcquireSkill`.
     - Bug fixed: Essence prices most tree entries with alternatives,
       `<item id="90045,98423" count="5">` (old or new Magic Tablet, the two
       editions of a spellbook, …). The parser read `id` as one integer, so
       every such cost was dropped and the skill was free. `required_items` is
       Java's `List<List<ItemHolder>>` now: one group per `<item>`, its ids
       the alternatives at the one count. `AcquireSkillList` and
       `ExAcquireSkillInfo` write each group's first alternative
       (`item.get(0)`); the class-coupon book check reads every alternative.
       The pledge trees keep their flat list; none of their items has a
       comma.
     - `RequestAcquireSkill` follows Essence: the `isCastingNow` (4690) and
       transformed/mounted (3028) refusals and the range check come before
       the pledge routing; `checkPlayerSkill` punishes (NONE) an under-level
       request, stops on a dual-class level (no dual class here), refuses SP
       and items with a failed `ExAcquireSkillResult` (278 / 276), checks
       `<preRequisiteSkill>` (2211 for Onyx Beast 617, 276 otherwise), checks
       every group before paying each with the first alternative held,
       removes the `<removeSkill>` ids, then spends the SP with a
       `UserInfo`. `giveSkill` sends the item list, `ShortcutInit`,
       `ExBasicActionList`, the success result (277), `SkillList` with the
       last learned id, `AcquireSkillList`, `ExStorageMaxCount` for
       1368–1372 and `restoreAutoShortcutVisual`. The old
       `AcquireSkillDone` and the full `UserInfo` after a learn are gone.
     - `SkillList`: the last-learned id is 0 unless named (it was -1), and
       toggles sort last, as Java's `_skills.sort`.
     - Kept from Java: the prerequisite refusal sends the items message for
       any skill but 617; `showSkillList` after a refusal only redraws a
       Fisherman's fishing list, and no Fisherman page offers one, so it
       sends nothing.
     - Not reachable: the `FISHING` acquire type (no page offers
       `FishSkillList`); no script listens for `ON_PLAYER_SKILL_LEARN`.
     - `data::skill_tree` tests re-based: the race-less Expand Warehouse
       (1371), Power Strike on the Warrior (1) tree, Warlord's Whirlwind and
       inherited Lucky (no common tree in Essence), the item groups (Warlord
       HP Recovery 2, Warg Divine Inspiration 3), and the Essence tree types
       (Duelist 88 → 2, Warg 250 → 249).
   - 10g-5. Done (E13.10g-5, 2026-11-09). `data::skill_data` and the
     enchant routes.
     - Bug fixed: the route map (`EnchantSkillGroupsData._enchantSkillTrees`)
       held each route bucket's `(first, last)` sub-level span, and
       `ExEnchantSkillInfo` wrote the span's start. Java registers a route
       for each built instance whose `subLevel % 1000 == 1`. Essence starts
       its spans at x000 (Dance of Medusa 4: 1000–1003), so the port
       offered route 1000 where Java offers 1001. Routes are those ids now,
       in Java's `HashSet<Integer>` order.
     - Tests re-based on Essence skills, each value read from the XML:
       Dance of Medusa 367 for the sub-levels (1000 is an instance but not a
       route; 1002 overrides MP 155, reuse 50 s, range 250 → 300, Spirit Ore
       4, the dispel rate 20, and runs two PhysicalDamage blocks at 10366);
       the 30-level `EnchantSkillGroups`; the 67 blank-named skills; and the
       `loads_real_dist_files` probes moved to the skills Essence has
       (Drain 4218, Phoenix Strike 766, Bleeding Shot 509, Earthquake 573,
       Magic Barrier Block 1358, Block Wind Walk 1359, Arcane Wisdom 336,
       Dryad Root's group 1203, the soulshot package 2078, Spellbook Paper
       2171, Transformation: Pirate 1800, …) with their Essence values.
   - 10g-6. Done (E13.10g-6, 2026-11-10). `data::npc_data`,
     `data::enchant_data` and over-enchant protection.
     - Bug fixed: Essence's `EnchantItemGroupsData` gives accessories the
       armour ceiling when no accessory group matched, then raises all three
       ceilings by 1. The port did neither and read a derived 0 as "no
       ceiling" (a documented deviation, now removed). The ceilings are
       16 / 10 / 10 here.
     - Bug fixed: Java picks the ceiling with `isWeapon` / `TYPE2_ACCESSORY`
       / `isArmor && !TYPE2_ACCESSORY`; the port keyed on `type2` alone and
       skipped armour of any other `type2`. Now `EnchantData::is_over_enchanted`.
     - Gap closed: `UseItem` runs the over-enchant check on the item being
       used (destroy, punish, stop), after the cursed-weapon hand-slot
       guard. Only the packet runs it, as in Java: the queued replay and
       the admin paths call `useEquippableItem` directly. Both call sites
       now send the two `[Server]` lines and the 6 s banner before
       `handleIllegalPlayerAction`, skipped with punishment NONE.
     - npc_data tests re-based on the Essence XML: 9886 templates (9861
       retail + 25 custom), Agathion Uthanka 1533 for the Folk stats, Gremlin
       20001 random 10, White Werewolf 20012 aggressive, Goblin 20003's two
       groups (70% adena; 0.0464% of 12 items), Mastie 34192's spoil list,
       Treasure Chest 18016's corpse time, Kernon 25054's nine groups, three
       fortune items and minions 25055/25056, the drop index folding the
       group chance into Short Bow (43.258 × 0.0464 / 100), npc 17006's
       status flags, 218 minion leaders / 410 entries, and clan / guard
       floors.
     - enchant_data tests re-based on Essence's ladders: ARMOR_GROUP 100 to
       +3 then 70/50/40/30/20, past +9 the last row (Java's fallback);
       FULL_ARMOR_GROUP has the same ladder, so the test checks the resolved
       group; weapons 60 at +5, scroll group 1 routes to ADEN_WEAPON_GROUP;
       the scrolls are Aden Weapon 93038, the plain A scroll 729 and the
       Incredible Enhancement Stone 98040.
   - 10g-7. Done (E13.10g-7, 2026-11-10). The remaining `data::*` tests.
     - Gap closed: `<player active_effect_id>` / `active_effect_id_lvl`
       (`ConditionPlayerActiveEffectId`) was not parsed, so Red's Scroll of
       Blessing (99878) could be used while its own buff (48400) was up. Now
       `Cond::ActiveEffectId(id, level)`, read off the effector's `Buffs`.
     - Re-based on Essence XML, every figure counted from the files:
       admin 494 commands; 1249 doors (130 click / 13 item / 26 skill /
       122 time, 70 open); Storm Cubic L1 (delay 15, power 60, hp > 1 %,
       4049 at 35 %); 459 buylists (256 + 203 custom; 1122 of 6429
       npc-served lines unpriced; 1323 limited lines in 122 files); the one
       route (custom Evi 80000, cycle, 26 points); no item auctioneer; 130
       sell-buff skills; karma loss rows 1 / 40 / 99; Benedict's Monastery
       and the Training Zone for the instance probes; Angelina's harbour
       list (the town teleporter files are gone); 21419 options, 1376 with
       skills; 3971 html files; 23 skill expressions; the pledge tree (78
       entries, 31 residence, 18 sub-pledge; the 18 clan skills a level-11
       clan sees); item probes 5134 / 29528 / 46644 / 72250; the
       `<conditions>` census (372 blocks with the custom mana potion);
       1134 multisell lists and the CB jewel list 600010; the Wolf Cub
       16104 and the Wyvern's Breath for pets.
     - Next: 10g-8, the red `game_loop` modules (npc_path, others_scripts,
       community_board, two_handed, damage, shop_stock, …).
   - 10g-8. Done (E13.10g-8, 2026-11-10). The skill-probe `game_loop`
     tests (suite 104 → 51).
     - Gaps closed, each against the Essence Java:
       - `TwoHandedBluntBonus`/`TwoHandedSwordBonus` read all 13 of Java's
         amount/mode pairs (pAtk … SkillBonusRange), not just pAtk; an amount
         of 0 adds nothing. `accuracyAmount` (Rage 293) is not a key Java
         reads — kept from Java.
       - `CanTransform` reads `transformId`: a flying form east of
         `GRACIA_MAX_X` gets SM 7364, a riding form for a VANGUARD_ALL_CLASS
         caster SM 2063. The event leg is item-only
         (`ConditionPlayerCanTransform`) and no item declares it.
       - `MAX_MOMENTUM` is read with base 1, as all three Java readers
         (`FocusMomentum`, `FocusMaxMomentum`, `GetMomentum`) pass: the Force
         cap is 1 + the `FocusEnergy` sum, 1 bare-handed.
       - `GetMomentum` counts as a periodic effect for the land guard.
     - Inert on this dist, so not ported: the servitor `expMultiplier` (Java
       applies it only above 1; its one carrier, 710, has 0.7) and
       `consumeItemInterval` (no carrier). `Curse Discord` 1163 has a real 20 s
       `<abnormalTime>`, but Confuse is instant and never enters the
       `BuffInfo`, so `CONFUSED` stays unreachable.
     - Re-based on Essence XML: Rage 293 / Frenzy 176 / 1609 / 45414 for the
       two-handed pairs; Focus Power 357 and the crit-damage carriers; Stun
       Stump 452; Resilience 1259 (5/10/15/20); Curse Discord / Seal of
       Mirage and Potion of Critical Escape 2074 (RandomizeHate, default
       100); Hard March 479 for the toggle upkeep; Orfen 48104 → transform
       211 (grants 48111) and Queen Ant 48103; transforms 165 / 221 for the
       walk-to-cast gate; Blade Blaster 6 (31 MP, CallSkill stun); Divine
       Rogue Deadly Blow 689 and raid boss 25372 for `Lethal`; Eye of Hunter
       359 / Eye of Slayer 360; Seal of Suspension's two `Reuse` buckets;
       Fist Weapon Mastery 210 (from level 11, 1612 at 5 %); Riposte /
       Counterattack / Damage Reflection for `DamageShield`; Memorable Raid
       Shield 15458 and Target Lock 47681; Deadly Strike 1632
       (`abnormalType` + `powerModifier`); Mystic Freeze 87056 → EffectPoint
       18619 (Day of Doom 1422 has no effects here); Holy Attack 4335 and
       the Ripe Snow Pumpkin 13400's attribute row; Servitor Recharge /
       Adventurer - Recharge, Wizard Ability: Mana Gain 646 (+20) and Eva's
       Blessing 51210; Silent Move / Stealth / Hide; Kat the Cat 1111 and
       Swoop Cannon 448; Wolf Food 2048 (1000); the Wolf Necklace 93960 for
       the real collar path (PetManager keeps Java's hardcoded 2375); Curse
       of Abyss 6435's target `OpCheckClassList`; casting speed 366 for the
       level-4 mystic; Wind Strike's 2 s hitTime; ~2300 NPC casters.
     - Next: 10g-9, the remaining red `game_loop` modules (npc_path and the
       geo tests stay red per D5; others_scripts, community_board,
       shop_stock, premium_rates, cruma, clan_hall, admin, …).
   - 10g-9. Done (E13.10g-9, 2026-11-10). The remaining red `game_loop`
     modules (suite 51 → 12: e2e_create, the D5 geodata tests, and two load
     flakes — Ignis and the Ruip door, both green alone).
     - Gap closed: drop and spoil counts are `(long) (Rnd.get(min, max) *
       rate)` as in Java (Salvation too), truncated; the port rounded and
       floored at 1.
     - Kept from Java, now pinned: a support-item success adds the support's
       step and then the extra level (+4 → +6); `CastleWarehouse` resets the
       Blood Alliance counter though Essence ships no 9911 template; the
       `TacticalSign*` handlers are registered but no ActionData row binds
       them; `NoRandomActivity` is registered but no spawn template uses it.
     - Re-based on Essence data: Warlord 3 gains Vortex 36 and Warrior's Shock
       Mastery 100 through the complete tree; the henna setclass test loads
       the categories; the noble tree ships 326 alone; the hero tree is
       Heroic Miracle 53100; Routes.xml ships FPC_Giran_Evi (26 nodes); nine
       emote rows; Roxxy's `showTeleportList`; Galladucci 3009701–04 and
       Alexandria 3009801; the fishing manual; 46 clan halls; Cruma as Java
       ships it (Carsus 2nd + 3rd floor), and its entry leaves
       CUSTOM_DIST_DEVIATIONS.md; the board's 600012 list, a synthetic
       reputation list, and `CommunityPremiumSystem` (False on Essence);
       Agathion Virgo / Capricorn; Sayha's Holy Water 49757 as the
       `ex_immediate_effect` item; Essence rolls no level gap before the drop
       chance; `Script` bypasses for the castle consoles and the newbie
       guide; 105 day/night templates, 210 phase groups, 221 script-owned
       groups; Katerina's priceless HP Potion 91912, Black's 1829 shelf, a
       synthetic `CASTLE_GUARD` list, and the 53-byte Essence item block; the
       dashboard catalog's Dagger 10 and Ancient Crown 3468; Dire Wyrm 22109
       for the finalized NPC stats; Tower Officer 18004 and Lector 30001 for
       the friendly/follow NPCs; ~9830 regen templates; 42 raid-point NPCs.
     - Found for 10h: the `SKIP(census)` sites were censused on the Interlude
       dist. Essence has 36 chance multisells, 3 lists with enchanted
       ingredients and a `-200` product (600024); all three are skipped in
       `multisell.rs`. The CUSTOM_DIST_DEVIATIONS behaviours (Advanced HQ
       half damage, `StrictDelevelSkillRemoval`, the accessory over-enchant
       ceiling, the HtmCache override) are still in the code.
     - Next: 10h — re-census all 28 `SKIP(census)` sites against the Essence
       dist and port what is now reachable (multisell first); remove the
       CUSTOM_DIST_DEVIATIONS behaviours to Java's.
   - 10h-1. Done (E13.10h-1, 2026-11-10). `MultiSellChoose` in full, as Java
     runs it.
     - Ported: chance lists (`ItemChanceHolder.getRandomHolder`, one roll per
       exchange, `chance="0"` rows walked past); enchanted ingredients checked
       and taken at their exact level, worn copies included; the five
       `SpecialItemType` currencies (clan reputation, fame, raid points, PC
       café points, honor coins) as ingredients and products with their own
       refusal lines; the npc re-check through the last folk npc for an
       npc-only list (GMs pass with a notice); `REQUIRED_S1` for a missing
       paired or enchanted instance; the obtained/earned messages; the
       inventory-only and maintain-enchantment re-send.
     - The by-id take is `PlayerInventory.destroyItemByItemId`: the first
       unequipped instance, else a worn one; several non-stackables need that
       many unequipped. The check pass counts unequipped only, so a worn copy
       never pays a by-id ingredient.
     - `MultisellData` caps a product's `enchantmentLevel` at the
       weapon/armor enchant group maxima (`getMaximumEnchant`, +4 on this
       dist); enchant data now loads before multisells.
     - Kept from Java: a failed take leaves the earlier takes standing.
     - Tests: Stone's chance list 3411907, Pona's +1 cloak list 3093604,
       600024's clan-reputation product, synthetic fame and raid-point
       ingredients; the clan test opens from its trader as its last folk npc.
     - Next: 10h-2 — re-census the remaining `SKIP(census)` sites against the
       Essence dist; then 10h-3, the CUSTOM_DIST_DEVIATIONS behaviours.
   - 10h-2. Done (E13.10h-2, 2026-11-14). The 24 `SKIP(census)` sites
     re-censused against the Essence data.
     - Ported: `enterObserverMode` stops the HIDE abnormal (Seclusion 47339 /
       47359 carry it; the SKIP said no skill did); action 51 opens the
       common recipe book even for a dwarf (`RecipeShopManageList(player,
       false)`); a mercenary posting stands its guard up for 3 s
       (`spawnMercenary`'s `scheduleDespawn(3000)`).
     - Confirmed inert on Essence, markers kept with Essence counts: transform
       templates (60, none with `<stats>`/`<defense>`/`<magicDefense>`/
       `<levels>`), armor-set skills (52, all `P`), appearance stones (no
       `lifeTime`, no race), combination/upgrade `announce` (none), the pet
       stance skill 6054 (no carrier), `ImmobilePetBuff` (1 skill),
       `FortSiege.ini` (no Orc Fortress commander spawn), the Olympiad
       per-IP limit (config 0), commission / mentoring (no producer), boats,
       airships.
     - Still cosmetic and unported: the summon sidestep's evade route (Java never
       calls `notifyActionEvaded`, so there is none to port).
     - Next: 10h-3, the CUSTOM_DIST_DEVIATIONS behaviours to Java's.
   - 10h-3. Done (E13.10h-3, 2026-11-14). The deviations are gone. Only the
     Advanced HQ half-damage was left in the code (the strict-delevel key,
     the accessory ceiling and `HtmCache` were already Java's): it takes
     `value/2 + value` now. The stale comments naming the doc are fixed and
     `CUSTOM_DIST_DEVIATIONS.md` says there are none.
   - 10i. Done (E13.10i, 2026-11-14). Closing census and the geodata tests.
     - The request census by class name against the spec
       (`../gitlab/L2J_Mobius/L2J_Mobius_Essence_10.1_SamuraiCrow`): 615
       request classes, 0 without a port. `ExElementalSpiritChangeType` is not
       in 10.1, so it is no gap. The 10h-2/10h-3 Java findings were re-read
       there and hold. (`../l2j_mobius/…Essence_6.3_Crusader` is an older
       snapshot, not the spec.)
     - The 8 geodata tests are removed from this branch (`loads_real_dist_geodata`,
       six `npc_path` tests, the tower-mob test): Essence geodata will differ.
     - `e2e_create` is green on Essence: its UserInfo parsers read the 15-byte
       header, the Essence STATS and equip-slot blocks; the expected stats,
       shortcut count (7), skills (16 ids) and the no-`QuestList` burst are
       Essence's; it waits for each reply instead of assuming the tail is empty.
     - Left: the Salvation merge (D3) when `salvation` moves; nothing else.
   - 10j. Done (E13.10j, 2026-11-14). The two cosmetic gaps, against 10.1.
     - `Player.isProcessingItem`: `helpers::is_processing_item` follows each
       request's `isUsing` (enchant item/scroll/support, appearance stone and
       extract item, compound pair, auto-peel box, adena distribution's adena).
       `RequestDropItem` refuses such an item (discard or augment message) and
       `AddTradeItem` answers "nothing happened", as `validateItemManipulation`
       does. Not ported: `PlayerInventory.removeItem` closing the window of a
       removed item (removals are scattered across the port), and the
       `Item.isAvailable` leg of item lists.
     - `SummonAI.avoidAttack`: a passive summon hit by anyone but its owner,
       owner within 140, not casting, arms `StartAvoid`; its next AI run walks
       it to a point on the 70-unit ring round the owner (geo permitting). The
       evade-notification route is not wired (the port has no NPC evade hook).
   - 10b-6a. Done (E13.10b-6a, 2026-11-09).
     - `Player.canDuel`: Java's full list and order (jail and events give
       the "in battle" reason; olympiad 2024, cursed 2023, store 2017,
       mount/boat 2027, fishing 2018, then PVP/PEACE/SIEGE/NO_PVP 2020).
       The fake-player duel branch reads the zones through
       `isInsideZone` now (active siege, not siege-zone membership).
     - `NoPvPZone` (`no_pvp.xml`, 18 zones) loaded; `ZoneFlags::no_pvp`
       follows `onEnter`/`onExit` with `PeaceZoneMode` (mode 1 skips a
       siege participant, mode 2 never sets it) and rebroadcasts the
       player. Read by `isInsidePeaceZone`, `Player.isAutoAttackable`,
       `canDuel` and the compass.
     - `isInsideZone(PVP)` is off under PEACE or NO_PVP; an instance with
       `<misc isPvP>` (coliseum, CTF, Pagan Temple) is PVP everywhere and
       never PEACE, and `isInsidePeaceZone` is false in one.
     - `<misc allowPlayerSummon>` parsed (no template sets it): summoning a
       player into any instance is refused with 650. The summon target's
       NO_SUMMON_FRIEND and JAIL zones are checked; NO_SUMMON_FRIEND covers
       an active siege zone too (one shared helper, two copies removed).
     - The compass tail is Java's: altered (EffectZone), siege war, PvP,
       peace, no-PvP, general, computed after every zone edge; dropping
       from siege war to general runs `updatePvPStatus`.
     - Dead on this dist: `TeleportToPlayer` (no skill uses it), the
       timed-hunting `noPvpZone` holder flag, `AttackableAI`'s peace
       aggro skip.
     - Found, queued: 10b-6b `AbstractRefinePacket.isValid`'s player
       checks; 10b-7 the duel re-port (`Duel.checkEndDuelCondition`'s
       winner/interrupted states, `isDuelistInPvp` with its message, the
       zone cancel, and the rest of `Duel`); 10b-8 `Player.sendInfo`
       (`RelationChanged` multi with summons and Java's
       `!PEACE || !NO_PVP` attackable bit, the reverse `rc2`, store
       messages, the transform `ExCharInfo`); 10e the zone-file census:
       Java loads every file in `data/zones`, the port skips
       `ctf_event_zone`, `fortress_hall`, `krateis_cube`,
       `olympiad_stadium` (10d), `respawn` (`RespawnZone`), `ssq`,
       `territory_war_hall`/`_teleport`. Also: an active castle siege
       zone sets PVP in Java, which `in_pvp_zone` does not read yet.
   - 10b-6b. Done (E13.10b-6b, 2026-11-09).
     - `AbstractRefinePacket.isValid`'s four layers on the four refine
       packets, in Java's order: the player (store 1972, trade 1975, dead
       1974, paralyzed 1976, fishing 1977, sitting 1978; cursed
       weapon, enchant request and open transactions silently), the item,
       the life stone in the bag (not worn), and the fee row then the fee
       item in the bag.
     - `RequestConfirmTargetItem` runs `isValid(player, item)` now (it ran
       only the fee-data check): a refused augmented item gets 1970,
       anything else "not a suitable item", after any player message.
     - `RequestConfirmRefinerItem` checks the fee row before the player,
       so a missing row sends no player message, as in Java.
   - 10c, the server-packet census (Essence `ServerPackets` against the
     port's writers), follows 10b.
4–9. Done (E13.3 and E13.4a–4g): the original item-system, commission,
   social, castle-war, shop and manager lists were absorbed by batch 3 and the
   4a–4g sweep; see their entries above.
10. Server-packet and config-key census (10a–10f, done), the red-test triage
   (10g, done) and the Essence re-census of the Interlude-era SKIP markers
   (10h). After 10h: re-run the coverage census (`coverage_census.rs`, the
   request, handler and packet counts), then the Salvation merge (D3) and the
   geodata tests once the user's geodata lands.

### E14 — Handler diff pass (2026-11-14)
Five read-only agents diffed the port against the 10.1 spec by area. Each
finding below was read on both sides by the agent; **I re-read each in Java
before fixing it** (status in brackets: `done`, `open`, `rejected`).

**Death, rewards, monster AI.** (D1) death exp penalty: 10% cap, no
`removeExp` message [done]; (D2) death reputation decay [done]; (D3) cursed
killer / flag / event gates around drop, clan-war kill and penalty [done];
(D4) `calculateRewards` party-damage looter (`mostDamageParty` leader) [done, event drop too];
(D5) Fortune Seeker Mark (47202) drops [done]; (D6) party branch overhit bonus and
`ExMagicAttackInfo(OVERHIT)` [done]; (D7) attack timeout: aggro list cleared,
refresh on attack-ready/finish-cast [done]; (D8) post-spawn calm `-(Rnd(5)+4)` and
`SetAggressiveTime` [done]; (D9) leashed mob walks home [done]; (D10) raid points: success message,
the one-point floor and `Hero.setRBkilled` [done]; `BONUS_RAID_POINTS` has no
carrier on this dist; (D11) party xp
cutoff side effects [done; the servitor exp penalty is inert, the only `expMultiplier` is 0.7]; (D12) `thinkActive` playable scan [done: summons included], return home and territory spawns [done], minion
follow [done]; (D13) 3D reward range, empty aggro list [done]; (D14) damage/hate `int`
truncation [done]. All [open] but D1–D3.

**Combat formulas.** (C1) shield angle 120 deg (auto-attack uses a 270 deg
cone, skills no angle); (C2) polearm sweep targets roll their own hit [done];
(C3) `calculateTimeToHit` bow 0.95 / dual 0.2726 + 0.6 [done]; (C4) HP
vampirism has no ranged exclusion, absorb truncates [done, C11 too]; (C5)
reflect gate `isHpBlocked`; (C6) blow on a perfect block doubles to 2 on
crit [done, S9 too]; (C1) shield arc [done]; (S4) Backstab skips CP [done]; (C7) player stats read as `int` [done];
(C8) `MULTI_HIT_SKILL_DEFENCE` [done]; (C9) magic-failure message [done], the mana
damage RNG open; (C10) physical skill crit balance args [done]; (C11) absorb truncation [done];
(C12) counter-attack skill level and messages [done]; (C13) `calcAtkBreak` DC_MOD/channeling/HP-blocked guards [done, bow branch and `breakAttack` included].

**Item handlers and requests.** (I1) trade exchange validation, weight, slots,
messages [done]; (I2) `TradeDone` guards [done]; (I3) `AddTradeItem` after
confirm [done]; (I4)
`AccessLevel.allowTransaction` enforced nowhere; (I5) item handlers
`Bypass`, `LimitedSayha`, `Maps` [done]; (I6) `UseItem` early guards (jail, trade, quest item [done],
store done; karma teleport inert at AltKarmaPlayerCanTeleport=True); (I7) equip slot messages [done]; (I8) UseItem
ensoul/variation windows [done]; (I9) `RequestDestroyItem` messages and guards [done except the
casting-consumes-item gate: now done];
(I10) `RequestDropItem` messages [done]; (I11) warehouse withdraw capacity, weight,
clan access [done]; (I12) warehouse deposit validation [done] (no manager range: the port keeps no last-folk NPC); (I13)
`RequestSellItem` checks [done]; (I14) item-skills Olympiad, skill condition and disabled gates [done]; the inventory 80%
leg has no carrier (the commission manager has no NPC on this dist); (I15) smaller handler gaps [done: see the 2026-11-16 client-packet audit below].

**Skills.** (S1) `subordinationAbnormalType` and irreplaceable hidden buffs [done: `ActiveBuff` carries the effector and an in-use flag, hidden buffs pump nothing and return when the higher buff goes; a hidden DoT's tick chain is not suspended];
(S2) `MagicalDamage` `repeatCount` [done]; (S1 is deferred: buff identity,
removal and DoT ticks are keyed by skill id, so two casters' bleeds need a
re-key first); (S3) `AbnormalShield` [done] / spheric barrier (no carrier);
(S4) Backstab ignores CP; (S5) debuff-block keyed on `hasNegativeEffect` [done];
(S6) `canBeStolen` [done]; (S7) Skill Mastery reuse `referenceId` [done]; (S9) FatalBlow
perfect block; (S10) `ManaHeal` FACEOFF [done]; (S11) reuse 10..1000 ms is no
timestamp [done]. All [open].

**Social, trade, shops, movement.** (P1) `TradeRequest` guards [done, busy lock included,
15 s expiry done]; (P2) `AnswerTradeRequest` [done]; (P3) `RequestPrivateStoreBuy` [done: range, instance, package, order, null list],
 (P4) `RequestPrivateStoreSell` [done]; (P5) `SetPrivateStoreList*`
guards [sell+buy: combat, NO_STORE, malformed list, buy-side item rules done]; (P6) sit/stand around private stores [done]; (P7) `RequestMagicSkillUse`
fall-through, `isBlockActionUseSkill` and the non-combat transform guard [done; no airships]; (P8) `MoveToLocation` Z correction
and overload message [done]; (P9) movement mode / keyboard movement [mode 0
done, `ValidatePosition` cursor-key sync, abnormal-z teleport and door last-position [done; login seed and out-of-bounds dispose not ported]]; (P10) `AttackRequest` [gates done, the
select-then-attack deviation kept]; (P11) join-pledge busy message [done]; (P12) restart point type 5 and the
feather button [done]; (P13) `Action` blocked by a pending trade request [done];
(P14) full-party answer [N/A: 10.1 has no `pendingInvitation` flag];
(P15) smaller message differences [done: same audit].


**Client-packet audit (2026-11-16).** Four read-only agents diffed the 300
top-level `clientpackets` against the port; every finding was re-read in Java.
Fixed: mail (no peace-zone gates where Java comments them out, the real guard
chains of `RequestSendPost`/`RequestPostAttachment`, weight checks on receive and
cancel, the delete batch order and echo, the in-progress-mail gate on
`CharacterDelete`); clans (no level gate and Unicode letters in names, power-grade
privilege refresh, draft-list leader check as written, crest oversize messages);
party (loot same-type guard, non-leader leader-change message, room oust quirk);
items and shops (`RequestUnEquipItem` guards, refund weight/slots and
punishments, buy karma gate, augment cancel, `Item.isAvailable` legs, freight
capacity, no NPC gate on package send); workshop (stand-up, guards, MAX_ADENA);
recipe book (cast and request guards, shortcut cascade); macros (name rules and
order); ignore list (pre-checks and refresh); target cancel (locked target),
ground skill order, `Action` invalid ids, small messages.
Kept as documented deviations: `DlgAnswer` claims the revive answer first (the
port's revive prompt is a text dialog, so there is no message id to gate on);
`RequestSendPost` cannot see an offline GM recipient's access level, and a
package sent to an offline recipient cannot count their stored freight (the
character tables carry neither); `RequestMoveToLocationInVehicle` (no boat
sails); a hidden DoT's tick chain is not suspended; `onActionRequest` still runs
before the handler's own guards; the Show Off social action's return value.

### Cross-cutting
- **Salvation merges (D3).** After each merge, re-check that removed systems
  stay removed. Re-run `config_boot_warnings` and `schema_parity`.
- **Tooling.** Add an Essence dat-schema to the vendored set. Point
  `gen-messages` at the Essence client once one is available.
- **Geodata.** Restore the 8 geodata tests once the user's geodata lands.
