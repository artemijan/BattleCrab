# Plan — Classic Interlude → Salvation

`main` moves from L2J Mobius **Classic Interlude** (protocol 110) to L2J Mobius
**Salvation** (`L2J_Mobius_05.0_Salvation`, protocol 140). The Interlude server
is frozen on the `interlude` branch; tag `interlude-final` marks the fork point
(`cd760097`).

Detailed evidence lives in three appendices. Read them before starting a
milestone; this file only orders the work.

| Appendix | Covers |
|---|---|
| [salvation/protocol.md](salvation/protocol.md) | Opcode tables, every packet whose bytes change, handshake/crypto/login, Rust file map |
| [salvation/engine.md](salvation/engine.md) | Model/engine delta, upstream drift vs chronicle change, formulas, skills, config, DB layer |
| [salvation/datapack.md](salvation/datapack.md) | XML format breaks, path moves, scripts, schema, `.ini` keys, client & geodata, deviations |

**References.** The new spec is
`../gitlab/L2J_Mobius/L2J_Mobius_05.0_Salvation` (`java/` + `dist/`). The old
spec, `../interlude_classic`, stays useful for one thing: diffing *why* the port
does something before changing it.

---

## The shape of the job

The two chronicles are closer than the version numbers suggest. Mobius Classic
Interlude was built on the same GoD-era engine that Salvation runs:

- **Same engine.** All 153 classes, including Ertheia and awakened ones, already
  exist in the Interlude enum. `Stat`, `EffectFlag`, `TraitType`, `TargetType`
  and `AffectObject` are the same.
- **About 80% of the Java diff is upstream drift.** Package moves, the `Config`
  split and renames come from 2.7 years of Mobius refactoring. Compared with
  *current* upstream Classic, Salvation differs by only about 3.7k lines in
  about 130 files.
- **The protocol is nearly the same.** Opcode tables, the game cipher,
  `KeyPacket`, `ProtocolVersion` and the **entire login server** are
  byte-identical. Only 43 server packets and about 10 client packets change on
  the wire.
- **The DB schema is nearly the same.** 93 shared tables, with 3 small column
  changes, 6 new tables and 3 dropped.

The real cost is **content**:
- Only 32 quest directories overlap.
- 167 of the port's 195 quest modules have no Salvation counterpart.
- About 530 Salvation quests, about 260 new AI scripts and 50 instance scripts
  are unported.
- Every item, skill and NPC file changed values, so every data-driven test needs
  a new baseline.

Rough effort, from the appendices:

| Area | Effort |
|---|---|
| Infrastructure + protocol to a playable login | ~2 weeks |
| Engine core | 10–15 dev-weeks |
| Content | Open-ended; dominates everything else |

---

## Decisions (settle before S1)

| # | Decision | Recommendation |
|---|---|---|
| D1 | **Production deploy.** CI deploys every push to `main` to battlecrab.com. | Retarget `deploy.yml` so prod deploys from `interlude`, **before** the first Salvation commit lands. See S0. |
| D2 | **What counts as spec.** Salvation HEAD Java includes 2.7 years of behavioural drift: crit on a 1000 scale, additive shot bonus, minimum damage 1, recipe model. | Salvation HEAD is the spec, drift included. "Dist is the specification" keeps meaning one thing. |
| D3 | **Interlude-only features**: lottery, soul-crystal absorb, mob groups, race village masters, class-change/Saga quests, Classic clan reward and hunting points, `global_tasks`. | Delete them from `main`; they live on in `interlude`. Do the deletion in one milestone (S9) so the census tests move once. |
| D4 | **Config layout.** Salvation renames `Character.ini` to `Player.ini`, adds `Database.ini`/`Threads.ini`/`IdManager.ini`, and renames `AltOly*` to `Olympiad*`. | Adopt Salvation's file and key names, and carry the Rust-only files over (`Dashboard`, `Logging`, `Monitor`, `Security`). |
| D5 | **Geodata.** Salvation ships **none**, and the Interlude tiles don't match the reworked Salvation world. | Out of this plan (user decision, 2026-12-21): the user makes new geodata from the client. The Interlude `.l2j` tiles were deleted the same day, with the tests that read them and the `spawn-pockets` tool; the server runs without geodata until the new tiles come. |
| D6 | **Client.** The tools default to `*_Classic-eu.dat`, and the launcher bundles the Classic client. | Out of this plan (user decision, 2026-12-21): the user writes new scripts on the client's side. |
| D7 | **Optional systems**: Ceremony of Chaos, Underground Coliseum, Krateis Cube, Block Checker (since ported, S7), Monster Book, Alchemy, Wedding, Captcha, fortresses. | Out of scope until the core is playable. All ported since (R20, R21), except Wedding and Captcha, which the configuration turns off. |
| D8 | **Business-logic deviations** (user decision, 2026-10-28). | **None.** `main` is strict Salvation Java parity. The CUSTOM_DIST_DEVIATIONS behaviours are not re-applied (S11 removes them), and Salvation's config defaults ship untouched. The infrastructure keys the port owns stay Rust-side: SQLite URL, `Dashboard`/`Logging`/`Monitor`/`Security.ini`, `ipconfig.xml`, `hexid.txt`, internal status, and `LoginHostname = *`. |

---

## Milestones

Each milestone ends with `cargo nextest run` and `cargo clippy` green. Tests are
re-baselined deliberately, never by blanket `--accept`.

### S0 — Fork hygiene (½ day)
- [x] `interlude` branch and `interlude-final` tag at `cd760097`.
- [x] Push both (`interlude` + `interlude-final`).
- [x] `deploy.yml`: production deploys from `interlude`, and `main` runs build
  and test only (D1). Add a staging environment for `main` later if wanted.
- [x] README, SCOPE and `docs/README.md`: state that `main` tracks Salvation and
  link this plan. Keep the "port is done" wording on `interlude`.

### S1 — Datapack swap and config layout (2–3 days)
- [x] Replace `dist/game` and `dist/login` with Salvation's dist. Keep the
  Rust-owned `dist/client`, `ipconfig.xml` and the extra ini files. (`dist/client`
  and the `l2r-tools` client commands were removed on 2026-12-09: the client is
  being rebuilt in UE 5.)
- [x] Apply D4: move the loaders to `Player.ini`, `Database.ini`, `Threads.ini`,
  `IdManager.ini` and `Development.ini`, and rename `AltOly*` to `Olympiad*`.
  Every new key without a consumer is listed in
  [salvation/config-keys.md](salvation/config-keys.md) with an owning milestone.
- [x] ~~Re-apply the operator's values~~. Dropped per D8: Salvation's defaults
  ship as they are. That includes `AllowedProtocolRevisions = 140`,
  `ServerListType = Normal` and `PacketEncryption = False`.
- [x] Code paths that Salvation's config switches on were ported or recorded:
  - Olympiad item rewards and the `MONTH` period.
  - Quest-item drop scaling (`QuestItemDropAmountMultiplier`).
  - Karma decay capped at 0 regardless of `MaxReputation`.
- [x] Env overrides follow the new paths: `DIST_LOGIN_CONFIG_DATABASE_URL` and
  `CONFIG_DATABASE_URL`. The deploy scripts read `Database.ini` and login
  `Server.ini`.
- [x] **Gate:** `config_boot_warnings` passes, so all config parses with zero
  missing-key warnings. The gameserver binary gets through config and stops at
  the first data loader (`experience.xml`), which is S2.
- **Left red for later milestones:** the test suites that read the datapack.
  They fail until S2 (paths and formats) and S12 (HTML, quests, clan halls,
  community board) land.
- **Post-S2-merge cleanups:** done. The `strict` delevel parameter, the
  grade-filter field and parser, and `initial_equipment_event` are gone, and
  the `Character.ini` comments under `data/` are renamed.

### S2 — Loader format fixes (≈1 week)
Gate: **the gameserver boots on the Salvation dist with zero loader warnings.**
- **Path moves to `data/stats/players/`:** skill trees, templates (`StartingClass`, `1stClass`…`4rthClass`, `Ertheia`, `BalthusKnights`), `classList`, `experience` (max level 110), `initialEquipment`/`initialShortcuts`, `karmaLoss`, `experienceLoss`.
- **The `<cond>`→`<conditions>` rename.** In skills, tell the 180 legacy `msgId` blocks apart from the 3,676 skill-condition blocks by the `msgId` attribute.
- **`Recipes.xml`:** rewrite `data/recipe_data.rs` for `<recipe><materials><product><npcFee><stat>`.
- **NPC data:** `<fakePlayer>` inside NPC XML replaces `FakePlayerVisualData.xml`; add the `<lucky>` element.
- **Henna:** `duration`, `skill`, `isPremium`.
- **Teleporters:** `feeId`, `name`, `questZoneId`.
- **Skill trees:** the new `skillTree`/`skill` attributes, and the ability, alchemy, dualClass, revelation and awakening trees. Load them all; consumers come later.
- **Skills XML:** `irreplaceableBuff` (spelling fixed), `replace`, `replacementSkillId`, and the level/sub-level expression evaluator. `EnchantSkillGroups` is now keyed by sub-level.
- **Spawns:** `locations`, `minions`, `banned_territory`, `spawnByDefault`. `spawn_data.rs` currently skips these.
- **Removals:** `LevelUpCrystalData.xml`, `ClanReward.xml`, `initialEquipmentEvent.xml`. Delete the loaders together with their consumers in S9, or stub them out here.
- **Done (2026-10-28).** The server boots with no loader errors. Two SkillData
  warnings move to S7: 94 renamed effect names with no handler (for example
  `MagicalAttack`→`MagicalDamage`) and the `OpNotAffectedBySkill` condition.
  The S7 work also covers five ignored skill tests and the missing
  AbnormalVisualEffect ids 247–250. Salvation data files with no consumer yet
  (agathions, alchemy, clan mastery, prime shop, daily missions, ensoul and
  others) get loaders together with their systems.

### S3 — Database (1–2 days)
**Done (2026-10-28)** in `m20261028_000001_salvation`:
- The 6 tables are created.
- `skills` and `level` are rebuilt on SQLite and altered on PostgreSQL.
- The 13 grand-boss rows are seeded with `ON CONFLICT DO NOTHING`.
- Entities are regenerated and `schema_parity` is extended.
- It is verified on SQLite and on PostgreSQL 17.

Items with nothing to do:
- `olympiad_fights.classed` already matched Salvation.
- The Zaken and Dr. Chaos rows are left in place. They are inert, because no
  `GrandBoss.ini` window names them.
- The paperdoll remap landed with the S5 layout, in `m20261029_000001_paperdoll_37`.

- Add one migration:
  - 6 new tables: `character_offline_play`, `character_offline_play_group`, `character_transmogs`, `item_special_abilities`, `mods_wedding`, `underground_coliseum`.
  - 3 column changes, done as SQLite table rebuilds following the `grandboss_real_hp` pattern: `buffer_schemes.skills` becomes varchar(512); `character_shortcuts.level` becomes not-null with default 0; `olympiad_fights.classed`.
- Regenerate entities (see DATABASE.md) and update `schema_parity`.
- **Paperdoll remap migration:** `items.loc_data` +5 for equipped slots ≥ 17 (see S5). Done in `m20261029_000001_paperdoll_37`. Still to do: test it against a copy of prod before the switch, since it cannot be undone cleanly on a live DB (`down` sends worn agathions back to the bag).
- `lottery` and `global_tasks` go in S9, together with their code.
- Seed data: grand bosses (Lindvior, Trasken, Beleth, Anakim, Lilith, Kelbim and Helios added; Dr. Chaos removed). Add fort rows only if fortresses come into scope.

### S4 — Protocol 140 (5–7 days)
Order follows [salvation/protocol.md §5](salvation/protocol.md):
1. **Opcodes:** `REQUEST_USER_BAN_INFO` moves `0x138` → `0x15E` (`client_packets/ex_opcodes.rs`). Rename `MoveBackwardToLocation` → `MoveToLocation`.
2. **`CharSelectionInfo`:** +1 header byte, +5 ints per character, −1 delete-timer for banned characters, hero as bool. **Gate: the character list shows.**
3. **Item encoding:** `write_item_entry` gains +2 zero bytes and the optional `SOUL_CRYSTAL` ensoul block.
4. **Two-phase `ItemList` / `ExQuestItemList`:** `sendType` 1 then 2, with int counts.
5. **`InventoryUpdate`:** header becomes `byte 0, int 0, int n`.
6. **`UserInfo`:** mask count hardcoded to **24** (not `VALUES.len()`); SLOTS block grows to 11 bytes.
7. **`ExUserInfoEquipSlot`:** 38 slots (needs S5).
8. **Gate: enter world** with a real p140 client.
9. **Smaller packets:** `AcquireSkillList` (i32 level, +dual-class byte, +isNew), henna packets (+duration), `GMViewPledgeInfo`, `GMViewCharacterInfo`, `ValidateLocation`.
10. **Remaining two-phase lists:** warehouse, package, trade, private-store manage, mail.
11. **Client reads:**
    - `SetPrivateStoreListBuy` ensoul arrays. These are mandatory: without them, item 2 onward desyncs.
    - Multisell and recipe trailing fields.
12. **System messages and NpcStrings** from the Salvation client: `gen-messages` with non-Classic dat defaults. Expect a compile-error sweep: 1,248 names change and 11 ids move.

Handshake, cipher and the login server need no code change; that is verified in the appendix.

**Status (2026-10-29).** Steps 1–7 and 9–12 are done; step 7 landed with
the S5 paperdoll. The step 8 gate still needs a real p140 client.

Notes on what was done:
- **System-message table (step 12):** regenerated from Salvation's
  `SystemMessageId.java`. The colour column still comes from the Classic dat,
  so re-run `gen-messages` against the client's `SystemMsg-eu.dat` once one is
  available.
  - The expected compile-error sweep did not happen, because gameserver uses
    its own hand-kept `sm_ids`.
  - Checking those constants against both Java tables found 12 whose ids were
    off by one or more, in Interlude as well. They are fixed here.
  - No Rust NpcString table exists yet.
- **Unchanged packets:**
  - `MultiSellList` and `GMHennaInfo` already had the p140 bytes, because
    null ensoul is the same two zero bytes.
  - `ExChangeAttributeItemList` and commission were not ported yet, so there
    was nothing to re-layout. Both were later written for p140 (R6, R9).
- **Client reads (step 11):** the multisell and recipe fields that p140 adds
  all trail the packet, so the existing readers already accept them.
  `SetPrivateStoreListBuy` now reads its ensoul arrays.
- **Pledge windows:** they now carry the castle, clan hall and at-war fields.
  - The roster is now a single `PledgeShowMemberListAll`, followed by an
    update for each sub-unit member.
  - Forts and the clan rank (`ClanTable.updateClanRanks`, every 20 min) are
    still 0.
- **Kept Rust's corrected version of two Java display bugs:**
  - Java's `HennaEquipList` counts dyes the player does not hold.
  - Java's `HennaItemDrawInfo` preview sums the worn hennas instead of the
    candidate dye.

### S5 — Foundations: slots, classes, levels (1–2 weeks)
- **Paperdoll 32 → 37:**
  - AGATHION1–5 sit at 17–21, and deco, belt and brooch shift by +5.
  - `BodyPart::AGATHION` mask is `0x3000000000`.
  - Touches `model/inventory.rs`, `enums::InventorySlot`, `PAPERDOLL_ORDER`, `RequestUnEquipItem` (which now takes a paperdoll slot) and the S3 remap.
- **Classes:**
  - Class ids 190/191 (Balthus) and the `CategoryType` Balthus groups.
  - Templates for 155 classes, with `baseCHA`, `baseLUC` and `basePSkillCritRate`.
- **Levels:** level cap 110 and pet level 110. Re-check the level-cap note in SCOPE.md against the new table.
- **IdManager:** read `IdManager.ini`.
- **Carried over from S4:**
  - [x] `ExUserInfoEquipSlot` (38 slots).
  - [x] The agathion slots in `GMViewCharacterInfo` and UserInfo SLOTS, plus the
    talisman and brooch slot stats.
  - [x] LUC/CHA in UserInfo and the henna packets.
  - [x] The multisell product body-part mask (`BodyPart.getMask()`).
  - [x] `CharSelectionInfo` keeps its own 33-slot `PAPERDOLL_ORDER` when the shared
    order changes.
- **Gate:** a level-1 character of each starting race can be created and logs in. A migrated Interlude character keeps its equipped items in the right slots.

**Paperdoll done (2026-10-29):**
- 37 storage slots (agathions 17–21) and 38 wire slots. `BodyPart` masks
  widened to `i64` for `AGATHION`. The `bodypart` names follow
  `BodyPart.fromName`: `agathion`, `rear`, `lear`, `rfinger` and `lfinger`
  are added; `chest,legs` is dropped.
- `equipItem` is ported case by case: the formal-wear block, the hair/hair2
  rules, the ear/finger fallback, and the talisman, brooch-jewel and agathion
  runs sized by `PlayerStat`. The sizes are the maximum (6/6/5) until
  `EnterWorld` finishes, then the counter and stats from `TalismanSlot`,
  `JewelSlot` and `AgathionSlot`.
- `RequestUnEquipItem` reads a paperdoll index (`BodyPart.fromPaperdollSlot`).
  Two consequences come from Java: any slot of a run unequips the run's first
  slot, and the cursed-weapon guard can no longer fire.
- The try-on preview uses `Inventory.getPaperdollIndex`, which is the raw slot:
  two-handed and paired items are skipped, a slotless item costs a slot. The
  Kamael filters are ported.
- `ExUserInfoEquipSlot`, `GMViewCharacterInfo`, UserInfo SLOTS, the multisell
  mask and `ShopPreviewInfo` follow. Character select keeps its 33-slot order.
- The `items.loc_data` migration is `m20261029_000001_paperdoll_37`.

**Classes, levels and IdManager done (2026-10-29):**
- Classes need no code table: the 155 templates (with 190/191 and the
  Balthus 139–146 under `BalthusKnights/`) and the `CategoryType` groups are
  data. `BaseStat` gains `CHA`/`LUC`; templates read `baseLUC`, `baseCHA` and
  `basePSkillCritRate` (absent everywhere, so Java's default 5, for S6).
- LUC/CHA are summed like the other six: template + dyes (81 dyes carry
  `luc`/`cha`) + armor sets. UserInfo, `GMViewCharacterInfo`, `HennaInfo`,
  `GMHennaInfo` and the two dye previews write them.
- Level cap 110 was already in place from S2. Pets now follow
  `maxPetLevel`: exp stops one short of the level-111 row, so pets stop at 110.
  A species without that row earns nothing, as Java's exception does.
- `IdManager.ini`: `FirstObjectId`/`LastObjectId` bound the id counter; an
  exhausted range logs "Ran out of valid ids" and refuses creation.
- The dye preview windows write Java's columns, `getX() ± getHennaValue(X)`
  (the worn dyes' total); the port used to add the previewed dye instead.
- `CharacterCreate` checks the client's race (0–6, `AllowedPlayerRaces` with
  the new `AllowKamael`/`AllowErtheia`, Ertheia female-only).
- Gate: `e2e_create::every_starting_class_creates_and_enters_the_world`
  creates all 13 starting classes and enters the world with each. The
  migrated-character half of the gate is `paperdoll_37`'s test; a run on a
  copy of prod is still to do.

- The pet window's exp bar: done 2026-12-21 (`PetSummonInfo`'s sp, level,
  exp, the bar's ends and the pet's load against its max load).
- Equipped items' own skills (the talisman and agathion slots, brooch
  jewels): done (`items::item_skills`).

### S6 — Stats and combat (1–2 weeks)
- **Stats:**
  - 4 new `Stat` keys.
  - A CHA bonus in the MaxHp and PAtk finalizers.
  - `ShotsBonus` 0.3 → 0.7 per enchant level.
  - A new `PSkillCritRate` finalizer.
- **Formulas:**
  - Crit rates on a 1000 scale, clamped to `[30, MAX_*]`.
  - Crit damage becomes `1 + critDmg·bal·max(0.2, 2 − defCritDmg)`.
  - Additive shot bonus.
  - `critMagicAdd`.
  - Minimum damage 1.
  - `activateRate > 99` lands for sure.
  - Dragon-weapon PvP defence.
- **Stat recalculation debounce:** decide on parity. Mark dirty and recalculate next tick; this is visible as a one-tick-later UserInfo.
- **Re-baseline `formula_parity` and the combat goldens**, each against hand-checked Java output, not against the new Rust output.

**Done (2026-10-29):**
- **Stats.**
  - CHA bonus in MaxHp/MaxCp/MaxMp, P./M.Atk, P./M.Def and both attack speeds (players only).
  - `SHOTS_BONUS` is `1 + enchant·0.7/100`, read through `asPlayer()`, so a servitor's shots stay at 1.
  - New `Stat` keys:
    - `CriticalRateSkill` (the `PhysicalSkillCriticalRate` effect);
    - the physical-skill and magic crit-damage `_ADD` pairs;
    - `DefenceMagicCriticalRate`/`_ADD`;
    - `DragonWeaponDefence`.
  - The `PSkillCritRate` finalizer: `basePSkillCritRate` 5 × STR bonus, clamped to `MaxPSkillCritRate` (2000, now read).
  - Magic crit rate is `calcWeaponPlusBaseValue`: base plus every piece's `mCritRate`.
  - `calcEnchantBodyPart`: R-grade +4 and up adds to:
    - P./M.Atk (chest, counted twice);
    - crit, magic crit and skill crit (legs);
    - accuracy (gloves);
    - evasion (head);
    - speed (feet).
  - `blessed` items take 1.5× in the R arms of every enchant table.
  - `SpeedFinalizer` runs in Java's order: a non-stance transform's `<moving>`, then the mount, `+ RunSpeedBoost`, × swamp, + feet. The GM speed cap is 10000.
- **Formulas.**
  - Crit rates use the 1000 scale with `[30, MAX_*]` clamps, and the defence stats act as reductions `1 − min(0.8, v − 1)`.
  - The magic level term fires when either side is 78+.
  - Crit damage is `1 + crit·max(0.2, 2 − def)`, plus `max(0, add − defAdd)`.
  - Shots are additive `2 + SB/100` everywhere except Heal.
  - `critMagicAdd` and `critPSkillAdd` (PhysicalDamage only, not HpLink).
  - Minimum damage 1 for auto-attacks, magic and physical skills.
  - `activateRate > 99` always lands.
  - Heal's grade arm reads the weapon's `crystalPlus`: R → 4, S → 2.
  - Dragon-weapon PvP defence.
- **Data.** The whole `AbstractStatPercentEffect` family parses as `PER` whatever `<mode>` says. Two `PvpMagicalSkillDamageBonus` effects omit it and had read as `DIFF`.
- **Re-baselined.**
  - `formula_parity` is retranscribed from Salvation's source: damage, heal, land rate, enchant tables, shots and all three crit arms.
  - The unit tests use hand-derived values.
  - `full_login_to_character_create` was hand-checked for a level-1 Human Mystic. STATS (3, 52, 599) and 8 starting skills (Commons adds Change Hair Accessory). The test now reads the p140 two-part `ItemList`.

**Open / carried over:**
- **Stat recalculation timing — kept deviation (2026-12-21).** Java's
  `recalculateStats` runs 50 ms later and folds the changes of those 50 ms into
  one pass; the port recalculates at once. The only visible difference is a
  UserInfo up to 50 ms sooner, and deferring would touch every stat change.
- **Effect handlers for S7:** all done (`StatBonusSpeed`,
  `StatBonusSkillCritical`, `AddMaxMagicCriticalRate`, the soul formulas,
  `PhysicalDamage`; `PVE_DAMAGE_TAKEN_*`, `BONUS_RAID_POINTS`,
  `AGATHION_SLOTS` and `SHOTS_BONUS` have their consumers).
  `AddMaxPhysicalCriticalRate` has no carrier in Salvation's data.
- **Transforms:** done 2026-12-21. 111 transforms are reachable on Salvation
  (the old census was Interlude's); 70 carry `<stats>`, `<defense>`,
  `<magicDefense>` and 69 `<levels>`. Ported: `<levels>`' `levelMod`, the
  transformed player's `getLevelMod` (P/M Atk, P/M Def, HP/MP/CP regen, skill
  damage; 1 for a form without a row, the usual for a stance), and
  `<defense>`/`<magicDefense>` as `getBaseDefBySlot`. Java reads neither
  `<stats>` nor the rows' hp/mp/cp/regen, so neither is kept. F273.
- **NPC caps:** done 2026-12-21. Only a playable (servitor, pet) is held to
  the player caps on P/M Atk, attack speeds, crit, skill crit and evasion, as
  in Java; other NPCs are uncapped and their evasion has no floor.
- **Pet max load:** `max_load` read a pet as 0 (no `BaseStats`), which also
  refused anything with weight given to a pet; a pet takes its CON from its
  template now (2026-12-21).
- **Level-up refill:** cleared in S11; a level gained refills CP only, as `PlayerStat.addLevel`.
- **Test environment:** the Interlude geodata was deleted on 2026-12-21 (D5), and with it the tests that read it (`geo::tests::loads_real_dist_geodata`, `finds_path_on_real_dist_geodata`, `npc_path_tests`, the tower-mob test) and the `geo` bench.

### S7 — Skills (2–3 weeks)
- **Effect renames:**
  - The `*Attack` handlers become `*Damage`.
  - `TriggerSkillByAttack/ByDamage/BySkillAttack` become `ByDamageDealt/ByDamageReceived/BySkillDamage`.
  - `PAtk`, `MAtk` and `ResistDDMagic` are removed.
- **About 18 new effects:**
  - Equipment and items: `AgathionSlot`, `CreateItem`, `CreateCommonItem`, `Crystallize`, `RemoveEquipPenalty`, `Ride`.
  - Survival and debuffs: `CheatDeath`, `Distrust`, `DispelCaster`, `FlipBlock`.
  - Skill mechanics: `LimitSkill`, `TrackLimitedSkill`, `ReplaceSkillBySkill`, `ApplySkillEffects`, `TriggerSkillWithDelay`, `MagicalSuccessResistance`.
  - Rewards: `BonusRaidPoints`, `WorldChatPoints`.
- **Conditions and targets:** `OpNotInEventSkillCondition`; `BalakasScope` renamed `ValakasScope`.
- **`AbnormalType`:** 22 added and 7 removed. `CommonSkill` changes.
- **Skill infrastructure:** the `TriggerCastInfo` queue, alter/replaced skills, and the reuse-message threshold changing 3000 → 1000 ms.
- **Census:** `coverage_census` gets a new denominator. Expect a large initial gap list, which is the point of the census.

**Slice A — damage renames (done 2026-10-29):**
- **Names.** The damage handlers parse under their Salvation names (`PhysicalDamage`, `MagicalDamage`, `MagicalDamageRange`, `MagicalDamageMp`, `PhysicalDamageHpLink`, `EnergyDamage`, `PhysicalDamageMute`, `TriggerSkillByDamageDealt`, `TriggerSkillByDamageReceived`), and the Rust variants carry the same names.
  - `PhysicalAttack` and `MagicalAttack` are now the P.Atk/M.Atk stat effects. About 1,700 dist effects had been read as damage.
  - `MagicalSuccessResistance` replaces `ResistDDMagic` in the registry.
- **New handlers.**
  - `PhysicalSoulDamage` (×(1 + 0.048·souls), raw trait, no crit add or `max(1)`, player casters only).
  - `MagicalSoulDamage` (mAtk ×(1 + 0.022·souls)).
  - Both take `souls = min(soulMaxConsumeCount, charges)` from the **charges** pool, as Mobius does.
- **Params.**
  - `PhysicalDamage`: `abnormalType`/`damageModifier`/`powerModifier` and `races`/`raceModifier`.
  - `MagicalDamage`: `debuffModifier` (Java's DEBUFF buff type, so triggered, toggle and dance debuffs don't count) and `races`/`raceModifier`.
  - `FatalBlow`: `abnormalType`/`abnormalPower`.
  - `EnergyDamage`: reads its own `chargeConsume`.
  - The skill fields `soulMaxConsumeCount`, `chargeConsume` and `isTriggeredSkill` are parsed.
- **Behaviour fixed on the way.**
  - `generalTraitMod` is multiplied raw (no `== 0 → 1` guard) by `calcBlowDamage`, `EnergyDamage`, `PhysicalDamageHpLink` and `PhysicalSoulDamage`.
  - HpLink's HP multiplier no longer scales a perfect block's 1.
  - `EnergyDamage` applies `PHYSICAL_SKILL_POWER` and `max(0)`, and its charge spend restarts the decay timer (`decreaseCharges`).
  - The skill-evasion gate now also covers `MagicalDamageRange`, `DeathLink` and the soul handlers.
  - `MagicalSoulDamage` no longer arms over-hit.
  - The mute family's `onStart`: `PhysicalDamageMute` aborts the swing; `PhysicalMute` aborts nothing (it had aborted cast and swing); `Mute` aborts the cast, raids exempt.
  - A `TriggerSkillByDamageReceived` trigger skill with SELF target is cast by its bearer.

**Triggers slice — done 2026-10-29.** Both `TriggerSkillByDamage*` handlers re-ported with every Salvation param:
- **Events:** `OnCreatureDamageDealt`/`Received` fire from the `reduceCurrentHp` analogs with a `DamageHit` context (DoT, skill, crit, reflect). That covers swings, skill hits, reflects, counters, zone damage, the servitor transfer and doors. On an NPC they fire after hate (`Attackable` order); the HP-block refusal moved after them, so a blocked mob still takes hate and still fires triggers.
- **Carriers:** live non-passive buffs, plus held passives whose `<passiveConditions>` pass (book, clan and augment grants; an NPC's template skills).
- **`SkillCaster.triggerCast`:** a shared port in `skills::cast::trigger`. It runs `checkCondition`, then `isSkillDisabled`, then a `disableSkill` lock (the new `DisabledSkills` component: no timestamp, not persisted). Then the affect scope, the `MagicSkillUse` broadcast (skipped while channeling) and the activation legs shared with a finished cast. A per-target queue (`World::trigger_casts`) reproduces Java's re-entrancy order.
- **Target handlers:** `resolve_npc_cast_target` became the creature-generic `resolve_handler_target`, taking `targetType` apart from the skill. `MY_PARTY` and `SUMMON` now follow Java for any caster, and `SUMMON` has no LOS gate.

**Magic type slice — done 2026-10-29.** `TriggerSkillByMagicType` re-ported with every Salvation param (`replace`, `skillLevelScaleTo`, `targetType`, `skillLevel` defaulting to 0). It fires through `trigger_cast` and the target handlers, and skips `CommonSkill` ids. The finish-cast event now fires where Java's `finishSkill` fires it: after the consumes and before `callSkill`, with the cast's own target. `triggerCast` fires it too, with the trigger's target. There is no loop guard, as in Java: a fired skill whose own magic type is in its carrier's list re-fires it. Real carriers are bounded by reuse, by chance, or by the fired skill dispelling the carrier (7097, 14839).

**`triggerCast` callers slice — done 2026-10-29.**
- **`trigger_cast`** gains Java's `ignoreTargetType = false` form (`trigger_cast_at_own_target`): the fired skill re-resolves its own `targetType` against the caster's selection after the reuse is spent. The finish-cast event still carries the original target.
- **`CallSkill`** reads `skillLevel` 0 (the effector's learned level) and `skillLevelScaleTo` (19 carriers). A called skill with a `hitTime` (20 of 103) checks `isSkillDisabled`, plays its `MagicSkillUse` and lands through a scheduled trigger cast (`CallSkillCast`).
- **Augment option triggers** use the `ignoreTargetType = false` form. The cast half now runs per affected target inside `callSkill`, before `activateSkill`, rolling each holder in turn.
- **Aura pulses** resolve through the target handlers for any effector and `trigger_cast` at each result. A synergy (`A6`) pulse lands on the holder first, and `onStart` no longer blocks its abnormal type.
- **NPC buffers** (arena, TvT, support magic) `trigger_cast`. The clan-hall manager's `castSkill` is `doCast`, so it now goes through the NPC cast (`npc::cast::cast_checked`).
- **`isNotBroadcastable()`** is Java's full set (`T`, `TG`, `AU`, `A5`, `A6`). It gates the player and NPC `MagicSkillUse` at cast start, `MagicSkillLaunched`, the toggle path and `trigger_cast`.
- **Not ported:** `skillSubLevel` on `CallSkill`. The skill model has no sub-levels, and the one carrier (Dissolve 11835's sub-levelled call) needs them.

**Sayune zones slice — done 2026-10-29.**
- **Data:** `SayuneData.xml` loads as `GameData.sayune` (the map tree of `loc`/`selector`/`choice`). `sayune_zones.xml`'s 84 `SayuneZone`s load with their `mapId`.
- **`SayuneZone`:** entering sets `ZoneId.SAYUNE` for a `SIXTH_CLASS_GROUP` player (or anyone with `FreeJumpsForAll`) who is neither transformed nor mounted, and starts `FlyMoveStartTask` (`ExNotifyFlyMoveStart` every second while listed in the zone and no flight is open). Leaving clears the flag.
- **Packets:** `RequestFlyMoveStart` (ex 0xAD) checks the summon, chaotic and other-request refusals, then opens a `SayuneRequest` on the zone's map. `RequestFlyMove` (ex 0x91) takes the next hop or the picked branch. Each hop sends `ExFlyMove`, broadcasts `ExFlyMoveBroadcast` to known players within 1000, then moves the player.
- **Elsewhere:** `checkUseConditions` refuses skills inside SAYUNE (SM 3648), and auto-use treats SAYUNE like peace.
- **Not ported:** `SayuneRequest.onLogout`, which is dead code in Java (only called from `onPlayerEnter`, where the request is always null). `hasRequests` covers the requests the port has: enchant, party invite and Sayune.
- **In practice** only Awakened classes (S8) or `FreeJumpsForAll` can jump, so the zones stay inert on a default config until S8.

**`reduceCurrentHp` remainder — done 2026-10-29.**
- **Amount after the damage events** (`combat::damage::damage_taken`): the `DAMAGE_LIMIT` cap (a GM attacker is exempt), then `PVP_DAMAGE_TAKEN` for a playable attacker or `PVE_DAMAGE_TAKEN` otherwise, then `PVE_DAMAGE_TAKEN_RAID` for a raid or raid minion or `PVE_DAMAGE_TAKEN_MONSTER` for a monster, each floored at -80. A player hit by a non-DoT skill with a cast range takes 0 when the attacker has no line of sight. The events still see the raw amount.
- **Effects:** `GetDamageLimit` and `DamageByAttack` (`PK`, `ENEMY_ALL`, `MOB`, `BOSS`) feed the new stats.
- **`reduceHp` for every creature:** a monster now gets the stun break and both creature kinds get the Real Target break (`Rnd.get(100) <= 3` on every non-DoT hit). The stun break follows `calcStunBreak`'s abnormal-time guard, so a stun doubled by Skill Mastery holds until it is back to its normal length. A GM whose access level has `giveDamage="false"` deals nothing.
- **NPC order** is `Attackable.reduceCurrentHp`'s: loot rights, `addDamage` (hate and the AI reaction, which now calls the minion pack), the raid curse, the second minion call, then the events and the HP cut. Before this, a damaging hit never called the pack.
- **Damage lines:** the attacker's `C1_HAS_INFLICTED` line reports the adjusted amount (moved into `reduceCurrentHp` by the next slice).
- **Kept:** the advanced-HQ halving, now a Java bug fix (F16).

**`sendDamageMessage` — done 2026-10-29.**
- **One sender** (`combat::damage_message`), called from the end of `apply_physical_damage` and door damage with the amount that landed, after the HP cut and any death. The call-site lines in the auto-attack and skill-damage paths are gone. Every `reduceCurrentHp` with an attacker now reports, so DoT ticks, reflect, counters, the servitor's Transfer Pain share, Open Chest and GM kills send the line too. Water and falling damage call it with the player as their own attacker.
- **Overrides:** `Player` (crit line, the `ExMagicAttackInfo` `CRITICAL` popup for a skill, blocked, `YOU_HIT_FOR_S1_DAMAGE` on a door or control tower, the damage line with the target as a plain string), `Summon` (to the owner: `PET_S_CRITICAL_HIT` / `SUMMONED_MONSTER_S_CRITICAL_HIT`, the line under the summon's NPC name, nothing when it hits its owner) and `Cubic` (to the owner, under the owner's name).
- **No miss lines:** Salvation never passes `miss`, so a missed swing sends no `C1_S_ATTACK_WENT_ASTRAY` / `C1_HAS_EVADED_C2_S_ATTACK`. The `DUELIST_FURY` term came in with the `DuelistFury` slice.
- **`Hp` / `HealPercent`:** both open with Java's dead/door/HP-blocked/raid gate. A negative amount is `reduceCurrentHp` (no counter, absorb or reflect) followed by a second `sendDamageMessage`. `Hp` now has that branch at all and truncates `PER` as Java's int arithmetic does.

**`Distrust` — done 2026-12-06.** Curse Discord (1163, `A2`, 20 s).
- **`onStart`:** a dead, non-monster, chest, raid or raid-minion target answers the caster `INVALID_TARGET`. Otherwise a random living monster within 1100 (3D) that is none of those becomes the NPC's `DistrustTarget`.
- **`DistrustAI.thinkAttack`:** replaces the NPC's whole `thinkAttack` (no hate, leash, faction call or cast). It drops to ACTIVE once the forced target is dead, and closes to attack range plus the target's collision radius before swinging.
- **`onExit`:** clears the target and goes walking and ACTIVE.
- **Census:** 53 more effect names are reachable from the class trees (`only_the_recorded_gap_is_reachable_from_a_skill_tree`, run ignored). The biggest are StatUp (16 skills), PullBack and AirBind (11), OpNotAffectedBySkill (10) and PhysicalDamageWeaponBonus (9). Essence already has StatUp, PullBack and OpNotAffectedBySkill.

**`StatUp` — done 2026-12-06, back-ported from Essence (E7, 0ce0d5311).**
- **Stats:** `STAT_STR` … `STAT_CHA` are real stats. `BaseStats` keeps the composed template + henna + armour-set values, and `refinalize` folds the `StatUp` modifiers on top as `mul × base + add`, clamped to `1..=200` (`BaseStatFinalizer`). It runs whenever the buff modifiers are rebuilt.
- **Carriers:** the territory benefaction skills (848–856) and the `StatUp` options. Salvation keeps LUC and CHA, which Essence dropped.
- **Census:** the nine benefaction skills come off `RECORDED_OUT_OF_SCOPE`.

**`PullBack` and the `FlyToLocation` timing — done 2026-12-06, from Essence (387c6e6c2, 1a612120a).**
- **Packet:** Salvation's `FlyToLocation` ends with fly speed, delay and animation speed, and the port's packet was 12 bytes short. `fly_to_location_timed` writes them; `slide_to_timed` carries them.
- **`KnockBack`:** reads `speed`/`delay`/`animationSpeed`. It now spares immobilized and invulnerable creatures, and a push is refused while a knock-down holds the victim (`ACTIVE_KNOCKBACKS`). Salvation has no `chance` param. Found F24.
- **`PullBack`:** behind `calcProbability(100, …)`; spares raids, town NPCs and the debuff-blocked; needs a walkable line. It lands the victim at the effector's x/y and the geo height under its z + 20, which is where Salvation differs from Essence's `getValidLocation`.
- **Not ported:** `KnockBack`'s alter-skill chain prompt (`ExAlterSkillRequest` to nearby sixth-class players targeting the victim). It waits for the alter-skill infrastructure.

**`OpNotAffectedBySkill` — done 2026-12-06, from Essence (19223f99b).** The caster carries no buff from the skill, or only a lower level when `skillLevel` is set. It gates Shield Charge and the other shield skills on Two-Hand Stance (10244).

**`AirBind` and the alter-skill chain prompt — done 2026-12-06, from Salvation's Java (Essence has neither).**
- **Prompt:** `ExAlterSkillRequest` (FE 0x10F), `Player._alterSkillActive` and the `EnableAlterSkills` key are in `skills/alter.rs`. A positive alter time arms the flag and schedules the `(-1, -1, -1)` withdrawal; any cast past the passive check withdraws it early (`Player.useMagic`).
- **Offer:** both handlers share it. Each non-Ertheia `SIXTH_CLASS_GROUP` player within 1200 who targets the victim and has no offer up gets their class group's chain skill: knock-back 10250…12000 for 3 s, Heavy Hit 10249…11999 for 5 s. Found F25.
- **`KnockBack`:** the push now makes the offer, which was the last gap in its port above.
- **`AirBind`:** has no stat of its own (the `BlockActions` beside it holds). The first bind marks the creature (`ACTIVE_AIRBINDS` → `AirBound`) and offers; a bind landing meanwhile offers nothing. `onExit` drops the mark, and its NPC `THINK` is the AI's next tick.

**`PhysicalDamageWeaponBonus` — done 2026-12-06, from Salvation's Java (Essence has no carrier).** It is the `PhysicalDamage` core with `pDefMod` but no pAtk mod, abnormal, race or crit-add terms and no `max(1, …)`. Its damage is multiplied by the bonus for the caster's attack type (FIST when unarmed). Nine skills carry it, Spectral Slash (19435) among them, and none declares a bonus, so on this dist it is a trimmed `PhysicalDamage`.

**`CpHeal` — done 2026-12-06, from Salvation's Java (Essence has no carrier).** A flat `power` of CP, clamped to `MAX_RECOVERABLE_CP`, on a body shared with `CpHealPercent`. Both now send Java's `S1_CP_HAS_BEEN_RESTORED` (1405) / `S2_CP_HAS_BEEN_RESTORED_BY_C1` (1406), even for 0; the percent one had been silent. Java's `ADDITIONAL_POTION_CP` term waits for the `AdditionalPotion*` effects, which are not ported.

**`CallLearnedSkill` — done 2026-12-06, from Salvation's Java (Essence has no carrier).** It trigger-casts the effector's own known level of `skillId`, enchanted when the skill is, at the effected, and does nothing when the skill is not learned. Ensemble Melody (19421) and Vanguard of Baylor (19449) call the four Bard melodies this way.

**`ChangeBody` — done 2026-12-06, from Salvation's Java (Essence has no carrier).** One `Rnd.get(100)` picks the first `<templates>` row with `min <= roll < max`, and the effected takes that transform through `transform(id, false)`: no transform skills, so a cursed player cannot use the form's own Dispel Transform. `apply_transform_state` takes `add_skills`. A `TransformSkillsWithheld` mark tells the revert there is nothing to take back, so a skill the player knows on their own survives it. `onExit` reverts. The port transforms players only; an NPC has no transform state here. The parser keeps the rows as a `templates` param (`id,min,max;…`).

**`TriggerSkillBySkill` and `TriggerSkillBySkillDamage` — done 2026-12-06, from Essence (4c1186727).** The Javas agree. `DamageHit` gains Essence's `skill_id`, filled from `apply_skill_damage`'s `quest_attack_skill` and at the counter, door and direct skill hits. Collector's Experience (952) and Templar's Frenzy (10101) are the tested carriers.

**`TriggerSkillByKill` and `TriggerSkillByAvoid` — done 2026-12-06, from Essence (e05d47383).** ByAvoid's Javas agree. ByKill's differ: Salvation has no `isToTarget` and always casts on the killer (`triggerCast(attacker, attacker, …)`), so that param is not ported. Berserker (10274) and the Evasion Counter family (818–820) carry them.

**`ReflectMagic` — done 2026-12-06, from Essence (part of 1f3faa6cf).** The Javas agree. `VENGEANCE_SKILL_MAGIC_DAMAGE` is the chance that a magic skill hitting its bearer lands on the caster instead (`Creature.onDamage`, after the counterattack roll). Shield Deflect Magic (916) gives 20–50 %. Essence's helper `helpers::stat_value` comes along. The rest of that Essence commit (MpShield, TransferDamageToPlayer, the stat caps) sits on Essence-only damage plumbing, so each of those gets its own slice.

**`MpShield` and `TransferDamageToPlayer` — done 2026-12-06, from Essence (part of 1f3faa6cf).** Both are `PlayerStatus.reduceHp` shares, taken after the servitor transfer and before the CP pool, inside the attacker-is-another block.
- **Mana shield:** Java's arithmetic as written: MP pays `amount − share`. When MP runs short it empties, Arcane Shield (1556) drops, and HP takes the rest.
- **Player transfer:** sent to the living party mate who cast the buff (`TransferDamageTo`), capped at their HP − 1, split by their mates in range. Found F26.
- **Damage line:** `C1_HAS_RECEIVED_S3_DAMAGE_FROM_C2` reports Java's `fullValue`, which the transfers lower and the shield does not.
- **sm ids:** 3255 and 3256 use Salvation's names.

**Several servitors per player — done 2026-12-06, groundwork for `SummonMulti`.** `SummonRef.servitors` is Java's `_servitors` list (summon order stands in for the hash map's), read through `servitors_of` / `first_servitor`.
- **Which call:** each former `servitor_of` site now takes the one Java uses: `getServitors()` loops, or `getFirstServitor`/`getAnyServitor`.
- **Unsummon:** `unsummon(summon)` retires one summon. `Summon` clears the servitors only, so a pet now stays out.
- **Action bar:** the orders go to every servitor, each skipping (or, for Move and Unsummon, stopping at) a betrayed one. Unsummon takes the targeted servitor alone when there is one.
- **Persistence:** every live servitor is saved and restored, one `character_summons` row each, matched back by reference skill.
- **Fixed on the way:** `//show_pet_inv <owner>` read the servitor link and never found a pet; Betray ordered the owner's servitor instead of the betrayed summon.

**`SummonMulti` and `SummonPoints` — done 2026-12-06** (Salvation only; Essence has no carriers).
- **Points:** Superior Summon Mastery (11254, 19551) grants `MAX_SUMMON_POINTS`. Each `SummonMulti` servitor (the 18 Summoner servitors, Cute Bear 11256 and the rest) stores its cost, and `PetSummonInfo` reports used/max.
- **Summon:** `SummonMulti` spawns beside the servitors already out while the points fit.
- **`CanSummonMulti`:** now Java's whole ladder: refuse beside one point-free servitor or after five, then the summon gate and the points cap.
- **`Summon` lifetime:** a carrier without `lifeTime` now lasts 3600 s, Java's default, not forever (four skills in 19000–19099 and 10300–10399).

**`UnsummonServitors` — done 2026-12-06.** The Summoner's spirit transformations (929–931) unsummon each of the caster's servitors. Despawning ends their attack, cast and effects in one step.

**`ServitorShare` — done 2026-12-06, from Essence (84a88ff50, by hand).** While the owner holds an `ABILITY_CHANGE` buff, each summon's recompute folds in that buff's stat modifiers plus `owner.getValue(stat) × fraction` for every share (Servitor Share 1557, Ultimate Servitor Share 11288).
- **When servitors recompute:** after the owner's stats change and once more when the buff ends; a pet updates only on its own recomputes. The owner-side hook sits in `broadcast_user_info`, where every player recompute on this port ends. Essence hangs it on its stat-pump pass instead.
- **Stat names:** `Stat::from_xml` gained the ten that the share names use.
- **Found:** F27.

**`RebalanceHPSummon` and `SacrificeSummon` — done 2026-12-06.**
- **`RebalanceHPSummon`** (Servitor Balance Life 11299): the caster and their living servitors within `affectRange` share one HP percentage. It reuses RebalanceHP's two passes, now a shared `rebalance_hp`.
- **`SacrificeSummon`** (Sacrificial Soul 11152): aimed at a summon, every servitor of the caster dies by its own hand, and the caster gets "Your servitor has vanished" (1521).

**`Hide` and `Detection` — done 2026-12-06, from Essence (f6246dc5b).**
- **`Hide`** (922, 10517, 10784, 30009): the player is invisible while the `HIDE` buff is up, through the same `set_invisible` as GM `//hide`. Whoever targeted them lets go: a monster forgets its aggro, and each stops its swing and cast.
- **`Detection`** (933, Flare 10785): strips `HIDE` off a hidden player outside the caster's party, clan and alliance.
- **Java check:** the two Javas differ only in API spelling.

**`Disarm` — done 2026-12-06, from Essence (part of 45e648c36, by hand).**
- **The effect** (485, 775, 794, 10273): a player's right-hand weapon comes off silently and is remembered; it goes back on when the buff ends, if it is still in the bag.
- **`DISARMED`:** the new effect flag, with the mounted check, makes `UseItem` refuse any hand-slot item ("You do not meet the required condition to equip that item", 1518).
- **Left on Essence:** that commit's `DisarmShield` (not in Salvation) and `CpHealOverTime` (no Salvation carrier).

**`AbsorbDamage` and `CheatDeath` — done 2026-12-06, from Essence (52205deff).**
- **`AbsorbDamage`** (Blessing Barrier 11621/11622, the R-grade +6 set skills, Tanzanite - Barrier, Barrier of Ferios): an `OnCreatureDamageReceived` override. `DIFF` soaks up to `damage` in all and ends the buff on the hit that empties it; `PER` cuts each hit by that many percent; DoT ticks pass. Salvation's Java has only `damage` and `mode`: Essence's `hits` and `casterHpMod`, and its exit-time stop, stay on Essence.
- **`CheatDeath`** (Shillien Protection 19212, Summon Phoenix Cubic 10042): same Java on both branches. A lethal blow under the listener (and under neither `BLOCK_RESURRECTION` nor `RESIST_CHEAT_DEATH`) leaves HP as it was, sets the listed pools, trigger-casts the listed skills and, with `removed`, ends the buff. It wins over a duel's 1-HP stop, as in `PlayerStatus.reduceHp`.
- **Bare abnormals land:** a continuous skill with no `<effect>` but an abnormal type now adds its buff, as `Skill.applyEffects` does (Forbidden to Die's `BLOCK_RESURRECTION`).

**`ExpModify` and `SpModify` — done 2026-12-06, from Essence (2d074bb15).**
- **The effects** (XP buffs 9115–9118, Mentor's Guidance 9233, Morale Boost, the runes and candies): `AbstractStatAddEffect`s on `BONUS_EXP` / `BONUS_SP`, additive whatever `<mode>` says.
- **The multipliers:** `getExpBonusMultiplier` and `getSpBonusMultiplier` now add each stat's excess over 1 to the vitality bonus, floor at 1, and clamp to `MaxExpBonus` / `MaxSpBonus` when positive. Kill rewards read the sp multiplier for sp.
- **Left on Essence:** Essence's `minLevel`/`maxLevel` params and `ExpModifyPet`/`BONUS_EXP_PET`, which Salvation's Java does not have.

**`LimitMp` and `WorldChatPoints` — done 2026-12-06, from Essence (part of 6ad5bc891, by hand).**
- **`LimitMp`** (Seal of Limit 1509, Seal of Extortion 11603): `MAX_RECOVERABLE_MP`, the ceiling of every MP restore Java caps — the mana heals, `ManaHealOverTime`, the vampiric MP absorb and `CheatDeath`'s MP leg.
- **Regen:** `doRegeneration` now runs each pool only while it is under its `MAX_RECOVERABLE_*` cap (HP and CP too, which `LimitHp` already set), then clamps to the plain max.
- **`WorldChatPoints`** (Dignity of the Exalted 19222): `getWorldChatPoints` is `(WorldChatPointsPerDay + add) × mul`, read by the world-chat gate and the points-left count.

**`AbnormalTimeChange` and `Faceoff` — done 2026-12-06, from Essence (0fadf00a7).**
- **`AbnormalTimeChange`** (Devil's Sway 11095, Reset 11783, Beat Extension 19507, Divine Meditation 19428): over the effected's dispellable effects, of the listed slots when there are any, `DIFF` adds `time` seconds to what is left and `DEBUFF` restarts each debuff from the duration it landed with (`ActiveBuff::abnormal_time`, new). The icons go out again. A `mode` other than `DIFF`/`DEBUFF` drops the effect, as Java's constructor throws. F28 widens `DEBUFF` to buffs when slots are listed.
- **`Faceoff`** (10320): the `FACEOFF` flag; another creature's `Heal`, `ManaHeal` or `ManaHealByLevel` does nothing to its bearer (Salvation's `ManaHeal` checks it too, Essence's does not). `HpCpHeal` checks it too (ported later the same day).
- **Left on Essence:** that commit's `ServitorShareSkills`, not a Salvation effect.

**`Plunder` and `StealAbnormal` — done 2026-12-06, from Essence (bc08657a8).**
- **`Plunder`** (Wild Plunder 10700, Plunder 10702/10548, Reverse Plunder 19309): behind `calcMagicSuccess`, a live monster's spoil table is rolled and swept at once; its death rolls no second sweep. Salvation's handler differs from Essence's in two places, both ported: an already-plundered target answers "Plunder skill has been already used on this target" (3712), and `tryLuck` is asked once per sweep, doubling every count when Lady Luck smiles.
- **`StealAbnormal`** (Steal Divinity 1440, Blue Talisman - Buff Steal 8332): from another player only, `calcCancelStealEffects`' picks move to the caster with their remaining time. Salvation's handler has none of Essence's unstealable abnormal types. The pick is shared with `DispelByCategory` (`max` 0 takes one, negative takes none, as Java).
- **Left on Essence:** that commit's `UnsummonCubic`, not a Salvation effect.

**`BlockSkill`, `DisableSkill`, `SkillTurningOverTime`, `TransferHate` and `HpCpHeal` — done 2026-12-06, from Essence (part of 1e076ad06, by hand).**
- **`BlockSkill`** (Identity Crisis 1570, Quick Escape, Polymorph…): an `ON_CREATURE_SKILL_USE` listener; a skill of a listed magic type or id is refused in `checkUseConditions` with a bare `ActionFailed`, for players and NPCs.
- **`DisableSkill`** (Final Ultimate Defense 10017, Shadow Evasion, Release Guard): the bearer's known listed skills are locked with no end on start and unlocked on exit.
- **`SkillTurningOverTime`** (Mark of Trick 11262): each tick runs Spell Turning's body — no self, no raid, flat or `calcProbability` roll — then `breakCast`. Salvation's handler calls `breakCast` where Essence's aborts every cast; `break_cast` now also checks Java's `isMagic()`, so a physical skill (and a damage-break of one) is no longer broken.
- **`TransferHate`** (Shift Target 489, Diversion 10778): attackables near the caster move their hate of it onto the effected. `reduceHate`'s tail runs as Java has it: a mob that hated only the caster clears its list and goes calm before the hate lands.
- **`HpCpHeal`** (Radiant/Panic/Brilliant Heal, the Elise heals, health potions…): `Heal`'s scaling, then what HP cannot take goes to CP, each pool with its own message; `FACEOFF` refuses it.
- **`Heal` reshaped with it** (Essence's `scaled_heal`): `HEAL_EFFECT`/`HEAL_EFFECT_ADD` now come before the crit's ×3, as Java has it, the crit sends `M_CRITICAL` and the `ExMagicAttackInfo` crit-heal popups, and a static skill skips the m.atk and crit terms. `calc_heal` no longer takes `power` or the crit.
- **Not ported:** the `ADDITIONAL_POTION_HP`/`_CP` potion terms of `Heal` and `HpCpHeal` — the `AdditionalPotion*` effects are not ported yet. **Left on Essence:** that commit's `ResistSkill`, `Synergy`, `CallSkillOnEnemyDeath` and `ModifyVital`.

**`AttackAttributeAdd`, `StatBonusSkillCritical`, `Disarmor`, `ConvertItem`, `Compelling` and `BlinkSwap` — done 2026-12-06, from Essence (part of 136b4f643, by hand).**
- **`AttackAttributeAdd`** (Battle Ditty 11615, Command for Battle, the Tauti axes, Shilen's Presence): `amount` goes to the element the bearer is already strongest in, FIRE when none is positive. Salvation has no Essence `PumpGate`, so it is a new `StatQualifier::StrongestAttackAttribute` checked in `apply_modifier` against what is folded so far.
- **`StatBonusSkillCritical`** (Superior Light Armor Mastery 10503/10752): the physical skill-crit roll takes its stat bonus from the chosen stat instead of STR. Salvation's `BaseStat` has CHA and LUC too, so the ordinal runs to 7.
- **`Disarmor`** (Armor Breaker 10703): the chest comes off, `UseItem` refuses that slot while the buff lasts, and the same item goes back on at the end.
- **`ConvertItem`** (Change Weapon 1473, Dandy's Breath): the weapon becomes its `change_weaponId`, enchant kept. Items carry no attributes here yet, so Java's attribute carry-over has nothing to carry.
- **`Compelling`** (Tempted 19504, Compelling Wind 30014): the target runs to the caster, and a mob thinks again when it ends. Its `notifyAction(AFRAID)` does nothing on this revision.
- **`BlinkSwap`** (Replace 11272, Switch Places 30013): caster and target trade places; the dash is shared with `TeleportToTarget`.
- **`TransferHate`** no longer checks `effectRange`: Java asks `canStart` only of continuous effects.
- The equip messages now carry Salvation's names (`S1_S2_HAS_BEEN_UNEQUIPPED`, `EQUIPPED_S1`), and the mount disarm shares the new `send_equip_line`. **Left on Essence:** that commit's `ExceedingPhysical/MagicalAttackSpeed` and `DamageEnabledByClass`.

**`AutoAttackDamageBonus`, `CallRandomSkill`, `CheapShot` and `HairAccessorySet` — done 2026-12-06, from Essence (parts of 1a612120a, 0d44824c0 and ef6176714, by hand).**
- **`AutoAttackDamageBonus`** (Steel Mind 30520): it already parsed as a percent effect, but no stat took it. It now maps to `Stat::AutoAttackDamageBonus`, which `calc_auto_attack_damage` applies last, as Java does. Door swings get it too.
- **`CallRandomSkill`** (Coin of Maphr 19306): trigger-casts one of its `id,level` pairs, picked uniformly.
- **`CheapShot`** (Silent Mind 946): the `CHEAPSHOT` flag; a bow or crossbow shot costs no MP. Essence's pistol and ammunition changes in the same commit were left behind.
- **`HairAccessorySet`** (Change Hair Accessory 17192): flips the `HAIR_ACCESSORY_ENABLED` variable (shown by default) with Salvation's `HAIR_ACCESSORIES_*` messages. `UserInfo` and `CharInfo` now write the flag instead of a constant 1; the lobby already read it.

**`AddMaxMagicCriticalRate` and `ReplaceSkillBySkill` — done 2026-12-06, from Essence (parts of 1f3faa6cf and c52cf6c7a, by hand).**
- **`AddMaxMagicCriticalRate`** (Magic Potential 30031): raises a player's `MaxMCritRate` cap in the m.crit finalizer. Servitors and NPCs have no finalized m.crit here, so only the player cap moves.
- **`ReplaceSkillBySkill`** (Resonant Halo 19430: Radiant Crash 11509 → 11513, Resolving Bash 11510 → 11514): Salvation's handler, not Essence's — Essence keeps the client seeing the original id and redirects casts; Salvation does the swap in the handler. On start and exit: the replacement goes into the book (session-only: the save writes the original's row back), SKILL shortcuts at the known level are rewritten with `ShortCutRegister`, the original leaves the book (`removeSkill(…, false)`, its buffs stopped), `SkillList` is resent and `ShortCutInit` follows 1.1 s later. The skill tree (`acquire_skill_list`, `reward_skills`) skips an original that is swapped out, as `hasReplacedSkill` does.
- Java's buff carry-over compares the buff's whole `getAbnormalTime()` (seconds) with 2000, so only a buff of more than 2000 s is carried across; ported as written (Resonant Halo's originals are 20 s debuffs on enemies, so nothing here reaches it).
- **Not ported:** the passive `pump` path — no passive skill on this dist carries the effect.

**`MagicalDamageByAbnormal` and `TriggerSkill` — done 2026-12-06, from Essence (parts of e875ab689 and 10e9c9e1c, by hand).**
- **`MagicalDamageByAbnormal`** (Curse of Divinity 1439, Chain Magic - Dark Explosion 5522): `MagicalDamage`'s `calcMagicDam` with no debuff or race terms, × `(buffCount · 0.3 + 1.3) / 4`. `getBuffCount` counts the `BUFF` buff type only: no trigger, dance, toggle, debuff or passive. It dodges like the other damage effects.
- **`TriggerSkill`** (Arcana's Call 11387 → Lord of Arcana 11388): a player effector `triggerCast`s the skill on the effected. `targetType` and `adjustLevel` only gate it — the (adjusted) skill must exist and the target type must resolve — and Java then casts the plain `skillId`/`skillLevel` regardless; kept as written. `skill_variant` is Java's `getSkill` with its fall-back to the highest level.

**`OpSweeper` — done 2026-12-06, from Essence (the sweeper part of f027442a7, by hand).**
- Sweeper 42's cast condition, as Salvation's `OpSweeperSkillCondition` has it, runs in `conditions::op_sweeper` after target resolution. Java's wording matches Essence's, except that the not-spoiled line is `SWEEPER_FAILED_TARGET_NOT_SPOILED`. Each failing check sends its line ahead of the generic "unsuitable terms" line: not spoiled, no priority rights, corpse too old, or a full inventory (`YOUR_INVENTORY_IS_FULL` then `WEIGHT_AND_VOLUME_LIMIT_HAVE_BEEN_EXCEEDED_THAT_SKILL_IS_CURRENTLY_UNAVAILABLE`, sm 1123). A refusal can now carry several lines (`RefusalLine::Lines`).
- The `NpcBody` target handler no longer carries the spoil gate (it keyed off the `Sweeper` effect). The `Sweeper` effect is silent, as in Java (`checkSpoilOwner(…, false)`, `checkInventorySlotsAndWeight(…, false, false)`).
- Spoil ownership is `checkSpoilOwner`'s `isInLooterParty` (the command channel when there is one, else the party), where the port had the party alone. `sweep_fits` follows `checkInventorySlotsAndWeight`: one slot per loot line that is not stackable or not yet held, one unit's weight per line.
- `RECORDED_OUT_OF_SCOPE` is empty, and no condition gap is left on the dist. `coverage_census` is still ignored, waiting for S7's rebaseline.

**Drop, raid-point, fishing, rear-damage, reflect-resist and enchant-rate stats — done 2026-12-07, from Essence (its registry rows), with Salvation's consumers.**
- `BonusDropRate`, `BonusDropAmount`, `BonusDropAdena`, `BonusSpoilRate`, `BonusRaidPoints`, `FishingExpSpBonus` and `RearDamage` are percent effects. `DamageShieldResist` and `EnchantRate` are add effects.
- Kill drops: the killer's `BONUS_DROP_RATE` comes last in the chance chain, `BONUS_DROP_AMOUNT` (and `BONUS_DROP_ADENA` on adena) last in the amount chain, and `BONUS_SPOIL_RATE` after the premium spoil chance.
- Raid points: each earner's share is × their own `BONUS_RAID_POINTS`.
- Fishing: the XP and SP are × `FISHING_EXP_SP_BONUS`.
- `doAttack` (auto-attack and skill hit): × the attacker's `REAR_DAMAGE_RATE` from behind, unless the hit is a DoT. The reflect percent subtracts the attacker's `REFLECT_DAMAGE_PERCENT_DEFENSE` before the clamp.
- Enchant: a graded item's chance adds `ENCHANT_RATE`. The roll also gets Java's `|| player.tryLuck()`, which the port had left out.
- The `NpcViewMod` drop list and the `DropSearchBoard` search now share `npc::view::drop_view_rates`, Java's real-time rate chain at the viewer's rates. That brings in the per-item adena chance cap, the herb multipliers, the premium rates and the bonuses, all of which the two views used to leave at ×1. The drop list also skips a line whose chance is 0, as Java does.
- **Not ported:** `IMMOBILE_DAMAGE_*`, which sits next to the rear bonus in `doAttack`. It has no carrier on this dist and no stat here.

**`AdditionalPotionHp` / `Mp` / `Cp` — done 2026-12-07, from Essence (the potion half of 6ad5bc891, by hand).**
- **The item flag:** the heal handlers' `item.isPotion() || item.isElixir()` is a new `POTION`/`ELIXIR` etc-item type. An item skill that lands at once sets `World::skill_item_potion` around the apply. A cast item marks `CastState::item_potion`, and `finishSkill` sets the world flag around its target loop. A buff landed that way keeps `ActiveBuff::item_potion`, which the over-time ticks read.
- **The bonus, at Java's point in each chain:**
  - `Heal`: added to the power ahead of the shot terms.
  - `HealPercent`, `ManaHealPercent` and `CpHealPercent`: added after the percentage.
  - `ManaHeal`: added ahead of `MANA_CHARGE`. `CpHeal` before the clamp.
  - `Hp`, `Mp` and `Cp`: added into the `int basicAmount`, so the sum truncates.
  - `HpCpHeal`: added on top of each half, trimmed to the recoverable cap, and the line reports the sum.
  - `HealOverTime` and `ManaHealOverTime`: `bonus / ticks` per tick.
- `HealOverTime.onStart` now sends `ExRegenMax(abnormalTime, ticks, power)` (FE:01) for a player's `HP_RECOVER` regeneration, with a positive potion bonus folded in. Essence's Potion Mastery multiplier is Essence-only and not ported.
- This closes the `Hp`/`HealPercent` gap listed below. `Hp`'s heal branch now sends the restored line (even for 0). `HealPercent` applies `HEAL_EFFECT` (above 1) and `HEAL_EFFECT_ADD` (above 0) on a positive amount, and caps at `MAX_RECOVERABLE_HP`.

**`ResetInstanceEntry`, `VitalityPointUp`, `VitalityExpRate` — done 2026-12-07, from Essence.**
- `ResetInstanceEntry` (the 42 Extra Pass items): per listed id, `"<name> entry has been reset."` to the effector, with the name from `InstanceNames.xml` (`null` for an id it lacks). Its `deleteInstanceTime` has nothing to remove: no reuse time is ever stored on this dist (see `admin_instancezone`).
- `InstanceData` now loads `InstanceNames.xml`, as Java does. A template with no `name` takes its entry there, and a repeated template id keeps the first file.
- `VitalityPointUp` (37 potions and cakes): a player only. It calls the rate-free, not-quiet `updateVitalityPoints`, then sends UserInfo. Salvation's handler has no item refresh, unlike Essence's.
- `VitalityExpRate` (18 stones, circlets, talismans): a `PER` stat scaling the vitality exp/sp multiplier, with F29's fix.

**`PkCount`, `KarmaCount`, `GiveXp`, `ReuseSkillById` — done 2026-12-07.** PkCount, GiveXp and ReuseSkillById are from Essence (same Java). KarmaCount is from Salvation's Java; Essence has no carrier.
- `PkCount` (the PK scrolls): a player with PK kills moves by `amount`, floored at 0, then UserInfo. A clean record is left alone. Salvation's `setPkKills` is a plain store, so Essence's PK-penalty refresh does not apply.
- `KarmaCount` (the reputation scrolls): only negative reputation moves. `DIFF` adds `amount` capped at 0, and `RESET` (the top grades) sets 0, both through `setReputation`. That setter moved from crafting to `combat::pvp`. A mode other than `DIFF`/`RESET` drops the effect, as Java's constructor throws.
- `GiveXp` (Fortune Bags, Scrolls of Growth): below `level` the player gets `xp / 100 · percentage`, otherwise `xp`, through the two-argument `addExpAndSp`, credited to the effector. `GiveSp` now shares its guard, which checks `isAlikeDead` as Java does (it had checked `isDead`).
- `ReuseSkillById`: the effector's known skill has its running cooldown cut by `amount` ms, or cleared with its disable lock when `amount` is 0. Then `SkillCoolTime` is sent.
- **Parser fix:** `<mode>` was held only in the effect's modifier mode, so the builders that read it from the params never saw it. AbsorbDamage's four `PER` carriers (13339–13341, 35189) had absorbed a flat amount. The params now keep it too, as Java's `StatSet` does. AbnormalTimeChange read it the same way, but no carrier on this dist sets it.

**`RealDamage` and `RealDamageResist` — done 2026-12-07, from Essence.**
- `RealDamage` (13 skills, Einhasad's Strike, Mass Kill and the like): HP straight off, with no CP, damage events or modifiers.
  - `DIFF` is `power − power · (min(REAL_DAMAGE_RESIST, 1.8) − 1)`. `PER` is `power`% of the current HP, with none of Essence's level-gap scaling (Salvation's Java has none). No carrier on this dist uses `PER`.
  - Below 0.5 HP the target dies, and a player in an Olympiad match loses the bout (F259). The caster gets the damage line.
  - Spared: dead targets, doors, raids, HP-blocked or invulnerable targets, and NPCs that are not `Attackable`.
  - The fake-player gate has nothing to gate on this branch.
- `RealDamageResist` (the Empire Legendary Cloak augment) is a `PER` stat.

**`DuelistFury`, `ModifyVital`, `MagicalDamageByAbnormalSlot` — done 2026-12-07.** ModifyVital and MagicalDamageByAbnormalSlot are from Essence (same Java). DuelistFury is from Salvation's Java; Essence has no carrier.
- `DuelistFury` (Duelist's Fury 10319) raises a new `DUELIST_FURY` flag. Java's consumers are all wired:
  - `PlayerStatus.reduceHp`: the bearer takes no HP damage from an attacker without `FACEOFF`, DoTs and HP consumption included, as Java has it.
  - `sendDamageMessage`: that attacker reads `THE_ATTACK_HAS_BEEN_BLOCKED`. A summon's line asks its owner for `FACEOFF`.
  - `Lethal`, `MagicalDamageMp`, `ModifyVital` and `EffectList.add`'s debuffs: a player without the fury reaches no player with it.
  - Not wired: `Summon.reduceCurrentHp`'s owner line (still a listed gap below) and `Doppelganger`'s damage line.
- `ModifyVital` (Absorb Wind 16389): `SET`/`DIFF`/`PER` on CP, HP and MP, with no heal pipeline and no kill. Raids and raid minions are immune. `PER` keeps Java's `int / 100` truncation, and a missing `type` drops the effect.
- `MagicalDamageByAbnormalSlot` (Sword Wave, Soul Wave, Dark Spheres and others, 6 skills): the bare `calcMagicDam` nuke, only on a target carrying one of the listed abnormal types. It dodges like the other damage effects.

**`Synergy` — done 2026-12-07, from Essence.** Sigel Force (1928) pulses every 5 s while its buff is up.
- With both required slots on the caster (`SYNERGY_SIGEL`, `SYNERGY_EOLH`) and at least `minSlot` of the optional ones, it trigger-casts Party Solidarity (1955) at `min(count − 1, skillLevelScaleTo)`.
- A held Solidarity at another abnormal level is stopped first, and the next pulse casts the new level. Below `minSlot` it is stopped.
- `false` (a dead effector) retires only a toggle, as Java's `BuffInfo` does.
- Reuse note: the port keys reuse per skill, not per level as Java's `_reuseHashCode` does. Solidarity's 5 s reuse equals the pulse period, so the level swap still lands on the next pulse, as in Java.

**`Ride` — done 2026-12-07, from Essence.**
- The custom mount skills Twilight Dragon (49991, a strider) and Wind Dragon (49992, a wyvern) mount a player through `mount(npcId, 0, false)`. The mount type comes from `MountType.findByNpcId`, which moved from `user_commands` to `admin::mounts`.
- **Mount split, as Java has it:** `mount_player` is `mount(Summon)`, with the siege-zone gate and the feed clock. The shared `mount(…, use_food)` has neither gate.
- **Behaviour change:** `//ride` now passes `false`, so an admin ride no longer gets hungry and ignores the siege zone, as in Java. The wyvern manager passes `true`.
- `AddTeleportBookmarkSlot` waits on the bookmark subsystem (since ported).

**`DamOverTimePercent`, `ResistSkill`, `TriggerSkillByHpPercent` — done 2026-12-07, from Essence.** Salvation's Java differs only cosmetically for the first two. The third drops Essence's two affected-by gates.
- `DamOverTimePercent` (Curse of the Plains / Dark Abyss, Awful Soup, Blood Siphon): `DamOverTime` with each tick a share of the current HP. Both share one tick body now.
- **DoT fix, both effects:** a toggle tick that would leave its bearer under 1 HP switches the toggle off with `YOUR_SKILL_HAS_BEEN_CANCELED_DUE_TO_LACK_OF_HP` (610), as Java's `DamOverTime` does. The port had lacked that branch. The Momentum Charge (10280) period test now refills HP after the cast: at the rebuilt 138 HP, the toggle's own `DamOverTime` correctly cancels it on the second tick.
- `ResistSkill` (Frozen Cores, the Giants protection potions): `isIgnoringSkillEffects` at the top of `apply_skill_effects`. The first holder of an id fixes its level, and a level below 1 matches any level.
- `TriggerSkillByHpPercent` (Empire Legendary Cloak augment 28016 → Invincibility 28017 at 30% HP or below): fires on `refresh_on_hp_change`, the port's `ON_CREATURE_HP_CHANGE`.
- **Cost:** both hooks start with `holds_effect`, a non-allocating scan of the same sources as `started_skills`, so creatures without a carrier pay no list build. Unlike Essence's gate, it includes the clan and augment skills; the cloak carrier is an augment.
- `ResistSkill` does not gate the self-effects, which the port applies outside `apply_skill_effects`.

**`TeleportToSummon` — done 2026-12-07, from Essence; `Escape` FORTRESS and `TakeFort` deferred.**
- `TeleportToSummon` (Return, 11775): the caster dashes 25 units behind the effected player's first servitor, refused at 2D distance ≥ `distance` (1000). A servitor effected resolves to its owner (`Summon.asPlayer`). Salvation's Java has none of Essence's `summonId` or recall-creature targets. With no servitor Java throws, so nothing happens. `teleport_to_target`'s body is now the shared `dash_behind`.
- `Escape` already ports TOWN, CLANHALL and CASTLE. Its remaining gap is `FORTRESS` (the two Scrolls of Escape: Fortress, 2364/2365). Salvation's Kratei Arena removal and Underground Coliseum refusal came with R21.
- `TakeFort` (Flag Display, 3318) only calls `fort.endOfSiege`. Salvation drops Essence's Orc Fortress flag drop and mail reward.
- Both wait on fortresses, which D7 keeps out of scope; they come back with that subsystem.

**`EnableCloak`, `InstantKillResist`, `IgnoreDeath`, `FlyAway` — done 2026-12-07, from Salvation's Java (Essence has no Rust for them).**
- `EnableCloak` (97 armor-set passives: Dynasty, Vesper Noble, Moirai, Vorpal, Elegia, …) opens the cloak slot. The items' `cloakStatus` condition, which the port had held constantly false, now reads `can_equip_cloak` (players only, as Java's `isPlayer()`). That rests on the Interlude-era note that the setter has no caller, which is wrong for Salvation. F30 applies.
  - A set losing skills on unequip now runs `check_item_restriction`, as `ArmorSetListener.notifyUnequiped` does, so the cloak comes off with "your armor set is no longer complete". An equip never sweeps.
- `InstantKillResist` (19: talismans, Curse Exposure, accessories): a flat add to `Stat::InstantKillResist`. `Lethal` now rolls it first, as Java does: a hit sends `C1_HAS_EVADED_C2_S_ATTACK` (2264) to the victim and `C1_S_ATTACK_WENT_ASTRAY` (2265) to the attacker (a summon's line goes to its owner), and nothing executes. The roll is made even at 0, so every Lethal now spends one more roll.
- `IgnoreDeath` (Last Patience, Mass Servitor Ultimate Defense, Steel Mind, …): effect flag `IGNORE_DEATH` (bit 30). The new `is_undying` (GM undying, `is_invul`, or the flag) floors HP at 1 in the player and NPC damage paths and in `RealDamage`. Before, only the GM flag on players did; NPCs had no floor at all. Java's UNDYING zone term has no zone on this dist.
- `FlyAway` (31: Gust, the Antharas/Valakas stuns, …): the effected is thrown to `effector + effected collision radius + radius` from the effector, along the line through it, `THROW_UP`. A creature already farther out is drawn in, as in Java. F31 applies. `fly_creature_to`'s packet tail is now the shared `fly_to`.

**`MagicalDamageOverTime`, `CrystalGradeModify` — done 2026-12-07, from Salvation's Java (Essence has neither).**
- `MagicalDamageOverTime` (Ignite, the Marks of Weakness/Void/Plague): the shared DoT tick, with each tick a `calcMagicDam` hit (no shots, no crit, the failure roll on every tick) times the ticks multiplier, and the same lack-of-HP toggle cancel and `canKill` clamp.
- `CrystalGradeModify` (the Expertise Rune passives, 17569–17577, and the Runes of Crystal): `amount` grades on top of the expertise level for the grade penalty, held to NONE..R99. F32 applies. `refresh_conditioned_passives` now ends with `refresh_expertise_penalty`, standing in for Java's stat update, which ends that way.
  - Its carriers still reach no one: they are rune items' bag passives, the unported `hasPassiveSkills` already on the plan. The test grants one directly.
- **Penalty fix:** the grade penalty had Interlude's rule, where both penalties were the grades over. Salvation's armor penalty counts the over-grade armor pieces (capped at 4), and the weapon penalty is the grade gap of the last over-grade non-armor item. Arrows and bolts are skipped.

**`GiveFame`, `RecoverVitalityInPeaceZone`, `StatBonusSpeed`, `PhysicalDamageSaveHp`, `AddSkillBySkill` — done 2026-12-07, from Salvation's Java (Essence has none of them).**
- `GiveFame` (the fame scrolls, 9439–9441): both sides players, the effected not alike dead; the **effector** gains `fame` through `set_fame_clamped`.
- `RecoverVitalityInPeaceZone` (the vitality treats, 16423, 17161–17163): every `ticks` tick a living player in a peace zone gains `amount`, capped, set quietly. Its `onExit` bonus of `amount × 100` never fires in Java: `EffectList.removeActive` drops the buff before `onExit` looks it up, so it is not ported.
- `StatBonusSpeed` (Superior Light Armor Mastery 10503, 10752): parsed as `StatBonusSkillCritical` is, into `Stat::StatBonusSpeed`. `SpeedFinalizer`'s term, the named base stat over 55, now adds to every base speed after the boots bonus. `BaseStat::from_java_ordinal` replaces the skill-crit reader's own table.
- `PhysicalDamageSaveHp` (Time Bomb 10803 and Bullseye 10804, fired from their debuffs' `<endEffects>`): a `physical_attack` kind with a raw trait mod and no `max(1, …)`, cut so the target keeps `saveHp`% of max HP. F33 applies.
- `AddSkillBySkill` (the ability passives Guardian's Guidance, Berserker's Eagle and Magician's Sight): `skills::added::refresh` runs at the start of `recompute_conditioned_passives`, the port's recalc, and raises the revelation skills 1 → 2 unsaved; the save writes the level from before. F34 applies.
  - Its carriers reach a player only by a GM grant or a stored row until the ability tree (`RequestAcquireAbilityList` and friends) is ported.

**`TrackLimitedSkill`, `LimitSkill` — done 2026-12-07, from Salvation's Java (Essence has neither).**
- `skills::limits`: a pair buff ending raises its 60-second Limit (Aeore for Celestial Protection / Celestial Party Protection, Sigel for Protection of Faith / Nine Aegis, Iss for Battle Rhapsody / Overlord's Dignity), up to 3. A tracked buff landing (Battle Prelude too) re-applies each Limit held, or at 3 removes that pair, itself included. A Limit landing cuts its pair to 5 s (Aeore 1–2), 24 s or 6 s (Sigel/Iss 1, 2). F35, F36 and F37 apply.
- Both hooks run once the buff is in the list, as Java's `addActive` has it: the landing tail of `apply_continuous_effects`, players and NPCs, and `handle_buff_expire` for any finish.
- **END-scope fix:** `<endEffects>` now keep only instant effects, as `applyEffectScope(END, …, false)` starts no continuous one. Protection of Faith's END `TrackLimitedSkill` (the only non-instant END effect on this dist) used to re-land the buff it ended once the effect became landable; it now does nothing, so only Nine Aegis raises Limit of Sigel.

**`ClassChange`, `TeleportToNpc` — done 2026-12-07, from Salvation's Java (Essence has neither).**
- `ClassChange` (the class panel's Class Change skills 1566–1569): `subclass::class_change_skill`. Refused while transformed or under Identity Crisis (1570), with Java's plain-text line. Otherwise it lays on Identity Crisis, leaves the Olympiad waiting list, switches to slot `index`, and sends `YOU_HAVE_SUCCESSFULLY_SWITCHED_S1_TO_S2` (1270), UserInfo, `ExStorageMaxCount`, `AcquireSkillList`, `ExSubjobInfo(CLASS_CHANGED)` and `AcquireSkillDone`; the other party members rebuild their windows. Java's 500 ms delay is a threading workaround and is not kept; `ExAcquireAPSkillList` waits on the ability tree.
  - `RequestMagicSkillUse` now lets 1566–1569 and the hair accessory toggle (17192) through unlearned at level 1, as Java does; the client casts them without anyone learning them.
- `TeleportToNpc` (Power of Sayha 9373, Instant Teleport 11363): this note once said that neither carrier declares the `npcId` Java requires. Both do, so Java loads the effect; it was ported on 2026-12-21 (`summoning::teleport_to_npc`).
- **Wire fix:** `SystemMessage` writes castle names and system strings as shorts in Salvation; the port still wrote Interlude's ints, which shifted every later parameter (the loot-rule lines, for one). `SmParam::ClassId` (type 15, short) is new.
- Deferred: `RefuelAirship` (Energy Star Stones 2647/2648) needs airships, which are unported (new gap below); `FlipBlock` (5852/5853) belongs to the Block Checker, out of scope under D7 (since ported).

**Shilen's Breath; `ProtectDeathPenalty`, `Recovery`, `HpCpHealCritical`, `DeleteTopAgro`, `MagicalAbnormalDispelDamage`, `AddPcCafePoints`, `AttackBehind`, `RemoveEquipPenalty`, `DetectHiddenObjects`, `ChangeFishingMastery` — done 2026-12-07, from Salvation's Java (Essence has none of them).**
- **Shilen's Breath** (14571) was unported: `death::shilens_breath`. Just before a player dies, `calculateShilensBreathDebuffLevel` rolls `DeathPenaltyChance` (new config, 20) scaled by the killer's `REDUCE_DEATH_PENALTY_BY_RAID/MOB/PVP`. An `isDeathPenalty` NPC (new template field) skips the roll. A playable killer counts only against negative reputation. There is no roll under Salvation/Phoenix, for a lucky newbie, on an event, under `PROTECT_DEATH_PENALTY`, in a PvP or siege zone, or for a GM. A hit raises the debuff one level (cap 5) with SM 1916. It is an `irreplaceableBuff`, so it survives the death, and each level's END `CallSkill` steps it down. F38.
  - `ReduceDropPenalty` now also grants the `REDUCE_DEATH_PENALTY_BY_*` twins (`deathPenalty`). They were dead in Interlude's Java and are read in Salvation's.
  - `Recovery` (Scroll: Recovery 2286) lowers the breath one level; it was the empty Interlude handler.
- `ProtectDeathPenalty` (Eva's Breath 14577) and `HpCpHealCritical` (Divinity of Einhasad 19209) are flags. The second makes the bearer's magic `HpCpHeal` crit; `Heal` does not read it. `EffectFlag` grew to `u64`: the 31 low bits were taken.
- `DeleteTopAgro` (Mischief 10526): `calcProbability(chance)`, then the most-hated entry drops to 0 (it stays listed) and the mob goes idle. It counts as a HATE effect for the `EVT_ATTACKED` gate.
- `MagicalAbnormalDispelDamage` (Mark Retriever 11271): nothing unless the caster stands and the target loses an effect of `abnormalType`, then the bare `calcMagicDam`. It dodges as the damage family does. An `amount` param throws in Java and the port drops the effect.
- `AddPcCafePoints` (PA Points 2841): `amount` added, clamped to `MaxPcCafePoints`, SM 1707 with the full amount. F39.
- Nothing to do: `AttackBehind` (Distortion 30512; Java's only reader of its flag is commented out), `RemoveEquipPenalty` (the Expertise passive 239; `expertise_level` already reads the grade off its level), `DetectHiddenObjects` (Nornil's Power 2353; no door on this dist is stealth) and `ChangeFishingMastery` (an empty class). The two buff carriers land their icon through the modifier-less guard.

**`TriggerSkillByDeathBlow`, `TeleportToPlayer`, `CallTargetParty`, `GiveItemByExp`, `CreateItem`, `CreateCommonItem` — done 2026-12-07, from Salvation's Java (Essence has none of them).**
- `TriggerSkillByDeathBlow` (Empire Legendary Cloak 28009 → Power of Darkness 19221): `triggers::fire_death_blow_triggers`, on the damage-received event after the damage twins. It fires on a hit of at least the bearer's current HP, DoT ticks included, and casts as the bearer. It shares the twins' chance, attacker-level and attacker-type gates. A carrier without `skillId` throws in Java and is dropped.
- `TeleportToPlayer` (Belief of the Exalted 19223): the caster jumps to its selected player, gated by `checkSummonTargetStatus` with refusals to the caster. F40.
- `CallTargetParty` (Master's Call 23249): the target's other party members are pulled to the target. It shares `call_party`'s loop. The caster, if in that party, stays put silently (`target == effector → false`).
- `GiveItemByExp` (Nevit's Gold Hourglass 18797): every 5 billion exp gained while the buff is up pays one Shining Scroll of Growth. The tally (`GiveItemByExpProgress`) is one per player, as Java's static map is, and it ends with the buff. It listens where `SoulEating` does: kill/quest exp and the resurrection restore.
- `CreateItem` / `CreateCommonItem` (172, 1320) set the craft level to `value`, which equals the skill level at every level; `crafting` already reads that level.
- Follow-up to Shilen's Breath: its chance roll runs on every player death that is not exempt, a player killer included (Java rolls before the reputation term), and before the cursed-weapon disappear roll. Three cursed-weapon tests had queued a single forced roll for that disappear roll, and the breath roll took it, which made them flaky; they now queue the breath roll first.
- Deferred: `SummonHallucination` (Clone Attack 10532) needs the `Doppelganger` NPC and its AI (since ported).

**`SphericBarrier`, the START scope and `TakeCastleStart` — done 2026-12-07, from Salvation's Java (Essence has neither).**
- `SphericBarrier` (Spallation 16843/30515, the Legendary Cloak's 28015/28019): `amount` onto the new `Stat::SphericBarrierRange`.
  - Its damage listener zeroes a hit, DoT ticks included, from an attacker farther away than `amount`. It shares `absorb_damage`'s loop with `AbsorbDamage`, in buff-start order, because `EventDispatcher` keeps the last *overriding* result and an in-range barrier hit does not override.
  - `calcEffectSuccess` resists a debuff from beyond the range. That clause sits beside the casting-`abnormalResists` one, and both now send `C1_HAS_RESISTED_YOUR_S2` and the `RESISTED` (6) `ExMagicAttackInfo` popup, as Java does. The casting clause used to resist silently.
- `<startEffects>` (Java `EffectScope.START`) are now built, instants only, into `Skill.start_effects`. `begin_cast` applies them to a creature target as the cast starts (`SkillCaster.startCasting`), for players and NPCs alike.
- `TakeCastleStart` (Imprint of Light/Darkness 19034/19035): with the siege of the artifact's castle running, its defenders hear `THE_OPPOSING_CLAN_HAS_STARTED_S1` (287) naming the skill (`announceToPlayer(…, false)`).
- The census is down to 29 entries: traps (17), fortresses (`TakeFort`, `TakeFortStart`, the two Fortress escape scrolls), teleport bookmarks, airships, the Block Checker, the Doppelganger, and `TeleportToNpc`, which Java itself drops.

**Traps — done 2026-12-07, from Salvation's Java (Essence has none).** `game_loop::skills::trap`.
- `SummonTrap` (the Kamael traps, 12 skills) lays the template as an NPC carrying a `Trap` component, a `SummonerRef` to the owner (so the friend/foe sweeps act as the owner, as `Trap.asPlayer()` does), and an empty `TargetRef`.
  - The trap is invulnerable, wears the owner's name as its title, and is listed in the owner's `SummonedNpcs`. A second trap unsummons the first.
- Hidden: until it goes off, only `can_be_seen` viewers get its `NpcInfo` or its packets. Those viewers are the owner, the owner's party, anyone who detected it, and everyone when it was laid in an arena. Olympiad opponents and spectators never see it.
  - The gate covers entering visibility, crossing regions, the spawn itself and `introduce_npc` (relocation). `is_auto_attackable` on a trap is "cannot see it", and clicking a trap only selects it.
- `TrapTask`: once a second. With a lifetime (30 s unless the skill says otherwise), it dances (`SocialAction 2`) for its last 15 s and goes off on itself at 0. It goes off on a creature as described below. Going off shows it to everyone, aims it and casts the trap skill 500 ms later; it leaves `hitTime + 300` ms after that.
- The owner hears the trap's damage under the trap's name (`Trap.sendDamageMessage`).
  - "Traps do not cause aggro" (F43) is applied in `minions::add_hate` (the port's `addDamageHate(…, 0, n)`), the attacked-wake +1, the damage hate and the skill's effect-point hate.
- `TrapDetect`: a trap at or under `power` is revealed to the detector, but only when the owner is flagged or PK, or the trap is in an arena. `TrapRemove` needs to see the trap (else `INVALID_TARGET`); then a trap at or under `power` goes, with `THE_TRAP_DEVICE_HAS_BEEN_STOPPED` (715).
- Flare (10785) stays as Java wrote it (decided 2026-12-08): it sweeps `INVISIBLE`, which after F42 includes traps hidden from the caster, but its `TrapRemove` refuses a trap the caster cannot see, so Flare answers each hidden trap with `INVALID_TARGET` and removes none.
- Not modelled: `ON_TRAP_ACTION` (no script listens), and rewards credited to the owner for a trap kill.
- The census is down to 15 entries: fortresses, teleport bookmarks, airships, the Block Checker, the Doppelganger, and `TeleportToNpc`.

**Teleport bookmarks (My Teleports) — done 2026-12-07, from Salvation's Java (Essence has none).** `game_loop::character::bookmarks`.
- Ex `0x4E` is sub-dispatched on its first int, as `GamePacketHandler` does: 0 info, 1 save, 2 modify, 3 delete, 4 teleport, 5 change (empty in Java).
- `characters.bookmarkslot` and `character_tpbookmark` load with the character, live on `Player` (`bookmark_slot`, `bookmarks` in id order), and are written with the character save like macros. Java writes each change at once. Character deletion removes the rows.
- `ExGetBookMarkInfo` now carries the slot count and the list, at enter-world and after every change.
- Saving spends `BookmarkConsumeItemId` (the My Teleport Flag, 20033, with its own "no flag" line; another item gets `INCORRECT_ITEM_COUNT_2`) and takes the lowest free id. Going spends a My Teleport Scroll (13016) and jumps without the random offset.
- `teleportBookmarkCondition` in Java's order: combat, siege state, duel, flying, olympiad match, paralysed, dead, drowning; saving also refuses in an active siege zone, clan hall, jail, castle and no-summon-friend zone; both refuse in a `NoBookmark` zone (`no_bookmark.xml` now loads) or aboard a boat. Not checked: `FORT` and `isInAirShip` (neither is ported).
- `AddTeleportBookmarkSlot` raises the slots; `CanBookmarkAddSlot` refuses past 18 with its own line (2390).
- Names and tags are cut to the columns' 50 characters; a longer one would otherwise fail the whole character save.
- F44 fixed.
- The census is down to 11 entries: fortresses (4), airships (2), the Block Checker (2), the Doppelganger (1) and `TeleportToNpc` (2). The traps note's "15" was a miscount: it was 13.

**Doppelganger (Clone Attack) — done 2026-12-07, from Salvation's Java (Essence has none).** `game_loop::npc::doppelganger`.
- `SummonHallucination` spawns `npcCount` clones of the caster, each a random step of up to 20 on from the last, starting at the target. Refused for a dead target, a mounted caster or a missing template.
- A clone looks like its summoner: `NpcInfo` now writes the `CLONE` block (the summoner's object id), `PVP_FLAG`, and the summoner's team and clan (a `Doppelganger` shows its clan anywhere, not only as a non-monster in a peace zone). The flag and team are taken at spawn; Java reads them live.
- It starts with the summoner's timed buffs, each for its full duration, runs to its summoner and follows it, and is attackable by whoever may attack its summoner. It carries a `SummonerRef`, so the friend/foe sweeps treat it as the summoner.
- Once a second it swings at the target, if neither side is dead, they are in neighbouring regions, a player target is outside peace zones and the clone isn't mid-swing or action-blocked. The summoner hears the damage under the clone's name. It goes after `despawnDelay` (17 s).
- Not modelled: the summoner's "has received damage" line (the three-argument `reduceCurrentHp` gap below, shared with `Summon`), the `isSiegeFriend` and event-team refusals, and the `OBSERVERS_CANNOT_PARTICIPATE` line to an observing summoner.
- F45–F48 fixed.
- Found on the way and fixed: the port's `NpcInfo` wrote `ABNORMALS` before `VISUAL_STATE`; Java writes `VISUAL_STATE` first, so a mob carrying an abnormal visual was misread by the client.
- The census is down to 10 entries: fortresses (4), airships (2), the Block Checker (2) and `TeleportToNpc` (2).

**Handy's Block Checker — done 2026-12-07, from Salvation's Java (Essence has none).** `game_loop::events::block_checker`; taken out of D7's deferred list.
- The four Entrance Managers (32521–32524) register a player on the smaller side of their arena, red on a tie, six a side at most. Refusals as Java: already on a roster, a cursed weapon, another event or an olympiad bout, and 10 s after leaving a roster; an olympiad registration is cancelled.
- With `BlockCheckerMinTeamMembers` a side everyone gets the ready request; more than half answering yes starts the match, after rebalancing under `HBCEFairPlay`. Rosters only change in the lobby (`RequestExCubeGameChangeTeam`).
- The match: players lose buffs and summons, are frozen 10 s, transformed into their side's Smidge (6035/6036), put on their side's mark, in a PvP zone and with the team aura. 16, 20 and 14 blocks come at 0, 1 and 2 minutes, half of each colour; the Block-Carrying Girl visits for 9 s in the first two rounds. Flip Block (`FlipBlock`, 5852/5853) turns an enemy-coloured block and scores; 30% of flips drop a Bond or a Land Mine.
- After 5 minutes the side with more blocks wins: 2 Block Checker Coins for ten flips, plus 8 and 5 to the winners' best two; a tie pays nothing. Everyone goes back to Handy without the event items, the transformation or the aura. A side emptied by logouts ends the match unpaid.
- Blocks never die, only get selected on click, and are attackable only from inside a match. In a match a player cannot force-attack or use a pet summon item, cannot register for TvT, and reads to other players as red = enemy, blue = ally (`getRelation`).
- Bond and Land Mine use the plain item-skill path: in Salvation they are `ItemSkills` items, so `EventItem`'s handler for them is dead code and is not ported.
- Not modelled: a block's colour on the client. Salvation's `NpcInfo` has no colour field, so the `NpcInfo` Java broadcasts after a flip carries nothing new; the port sends the same. When `EnableBlockCheckerEvent` is off, Java never loads the managers' script, so they show their own chat window; the port's script stays registered and shows nothing.
- F49–F53 fixed.
- Also removed a duplicate from the previous slice: the Doppelganger's peace-zone check copied `zones::in_zone`.
- The census is down to 8 entries: fortresses (4), airships (2) and `TeleportToNpc` (2).

**The scheduled airship — done 2026-12-07, from Salvation's Java (Essence has none).** `game_loop::space::airships`, `scripts::vehicles::air_ship_gludio_gracia`.
- One airship flies Gludio–Keucereus on `AirShipGludioGracia`'s eight-step cycle: a minute at the Wharf of Gludio Airships, out to the warp gate, a jump, 5 s, on to the Keucereus Alliance Base, a minute there, and back the same way. The Flight Devices (32609 Gludio, 32607 Keucereus) shout each departure and arrival (NpcStrings 1800220–1800223) when within 600 of the ship.
- A device's "Board the airship" boards the docked ship nearby. Refusals in Java's order, each with its line (2247–2257): transformed, petrified, dead, fishing, in battle, in a duel, sitting, casting, a cursed weapon, a combat flag, a pet, servitor or mount.
- Flight is the boats' model: `ExMoveToLocationAirShip` to each point, arrival after distance / 280, riders kept at the ship's position. A point with speed 0 is a jump: the ship and its riders teleport and stay aboard (`Vehicle.isTeleporting`). On arrival riders get `ExGetOffAirShip` and are set down at the dock; one who logs out aboard wakes up there.
- Riders walk on deck (`MoveToLocationInAirShip`), cancelling a target aboard is broadcast (`TargetUnselected`), and riders are drawn aboard for others (`ExGetOnAirShip` after `CharInfo`). The ship is in the visibility system: `ExAirShipInfo` when it comes into view, `DeleteObject` when it leaves.
- On board: no skills (`THIS_ACTION_IS_PROHIBITED_WHILE_MOUNTED_OR_ON_AN_AIRSHIP`, then `SkillCaster`'s own check), no summons (`CanSummon`, `CanSummonPet` and `CanSummonMulti` with `A_SERVITOR_OR_PET_CANNOT_BE_SUMMONED_WHILE_ON_AN_AIRSHIP`), and `OpCanNotUseAirship` now refuses. My Teleports, enchanting and the offline shop already refused any `InVehicle` rider.
- Also fixed in the boats: a rider teleported by anything but their own ship's jump is off the vehicle, as in `Player.teleToLocation`; before, a ferry pulled a teleported passenger back aboard. The boat packets (`RequestGetOffVehicle`, `MoveToLocationInVehicle`, `CannotMoveAnymoreInVehicle`) now need a ferry, so an airship rider cannot use them.
- F54 fixed.
- Dedup: `has_abnormal_type` (ensoul, bookmarks, PvP) and `is_fishing` (TvT) now each have one copy.
- The census is unchanged at 8: `RefuelAirship` is the clan airships' slice.

**Clan airships — done 2026-12-07, from Salvation's Java (Essence has none).** `game_loop::space::clan_airships`, `scripts::{vehicles::air_ship_controller, ai::areas::keucereus_alliance_base::lekon, ai::areas::keucereus_alliance_base::nottingale}`.
- Licences (`AirShipManager`): a level 5 clan's leader buys an Airship Summon License from Lekon (32557) for 10 Energy Star Stones and registers it at the Keucereus North or South controller ("register"). That clan gets 600 fuel in the `airships` table. The licences load at boot and a ship's fuel is written back when it is gone.
- The four docks (`SoIController`, `SoDController`, `KeucereusNorthController`, `KeucereusSouthController`), with Java's paths, oust points, teleport lists, fuel costs and landing movies:
  - "summon" (the airship privilege, a licence, no ship out, 5 Energy Star Stones) flies the clan's ship in. The controller shouts that it leaves in 5 minutes.
  - "board" puts anyone aboard the docked ship, with the scheduled ship's refusals.
  - An empty docked ship leaves after 5 minutes. One that enters a dock zone with riders lands: the movie, then a second later everyone is set down at the dock and the ship is gone. An empty ship away from a dock disappears at the next 10 s check.
- The helm (`AirshipAction`, actions 67–70):
  - Steer: Java's refusals in order, then too far from the helm.
  - Let go, the destination list (`ExAirShipTeleportList`), and get off (docked only; the captain just lets go).
  - The captain steers with `MoveToLocationAirShip` (ex 0x35): to a point west of Gracia's edge, stop, up or down 300 within Gracia's heights, or, docked, one of the dock's destination paths for its fuel cost (a jump at the end). A captain's `StartRotating`/`FinishRotating` turn the ship.
- Movement is now interpolated: the ship's position mid-flight is read off its line, so it can stop or turn anywhere. Arrivals are sequence-checked. A clan ship's dock-zone crossings mid-flight are found by sampling the line every half second (the zone itself is 3D and Java checks on every position update).
- Fuel: 10 a minute from the first minute, with the low-fuel (below 40) and out-of-fuel lines to the passengers. An empty tank flies at 5% speed. Energy Star Stones (2647 for 25, 2648 for 100) refuel: `RefuelAirship` with `CanRefuelAirship`, and Refuel Airship is the one skill allowed on board.
- `CharInfo` and `UserInfo` now carry a rider's vehicle id (and `CharInfo` the seat), as in Java.
- Also fixed: an item's skills were never checked against their conditions (Java's `ItemSkillsTemplate` calls `checkCondition`). The port now runs `check_cast` for each one but a pet summon's, with its refusal lines; the full suite found nothing that relied on the gap.
- F55 and F56 fixed.
- Dedup: the "S1 disappeared" message pair (crafting, ensoul, skill item costs) and `destroyItemByItemId` now each have one copy in `character::inventory`.
- `airships` is off the persistence census's unwritten list. The skill census is down to 6: fortresses (4) and `TeleportToNpc` (2).

**Gaps found while porting it** (each its own slice):
- **Salvation's ferries:** the port sails the Interlude routes; Salvation has `BoatGludinRune`, `BoatInnadrilTour` and `BoatRunePrimeval`. Ferries are also still outside the visibility system.
- The Adventurers' Guide and Black Judge scripts: done in R5 (2026-12-14).
- The ability tree (`abilitySkillTree.xml`, `RequestAcquireAbilityList`, `RequestResetAbilityPoint`, ability points) is unported, so `AddSkillBySkill`'s carriers can't be learned.
- `isHpBlocked`/`isInvul`, the summon owner line, the DoT burst and `ExMagicAttackInfo`: done in R4 (2026-12-14).
- **Olympiad damage tally:** done with R22.

**Souls and charges (slice B) — done 2026-10-29.**
- **Souls** (`skills::effects::souls`): `Player.souls` with `increaseSouls` (SM 2162), `decreaseSouls` (floors at 0, never refuses), `clearSouls` and the ten-minute `ResetSoulsTask`, staled by `souls_seq` like the charge task. `EtcStatusUpdate` now carries the count.
- **Effects:** `FocusSouls` (living player target, capped at `MAX_SOULS`, SM 2163 when full); `SoulEating`, whose pump feeds `MAX_SOULS` and whose exp listener absorbs a soul on a gain of at least `expNeeded` (SM 2186 at the cap, `ExSpawnEmitter` when the target is an NPC). The listener fires from `addExpAndSp` with the full `finalExp` before the level cap, and from the revive exp restore when there was a loss.
- **Force:** `MAX_MOMENTUM` is a real stat (base 0) fed by `FocusEnergy` (Sonic/Force Mastery and friends), replacing the hard-coded cap of 8. `FocusMomentum` caps at `min(maxCharges, MAX_MOMENTUM)`, skips the at-cap message for a triggered skill and sets charges without a client. `FocusMaxMomentum` and `GetMomentum` are ported; `GetMomentum` ticks on its own period (`GetMomentumTick`), not the skill's `DamOverTime` one. `setCharges` always restarts the decay task; `clearCharges` leaves it running, as in Java.
- **Cast finish:** `finishSkill` spends `soulMaxConsumeCount` souls, then `chargeConsume` charges (a short pool aborts the cast), before the item consume.
- **Conditions:** `SoulSaved` and `OpSoulMax` are real.
- **SoulBlow:** ×(1 + min(souls, soulMaxConsumeCount)·0.048) for a player caster, on the souls left after the spend.
- **Olympiad:** the end of a match clears souls and charges (`cleanEffects`).

**Gaps found while porting it:**
- **Olympiad `cleanEffects`:** done with R22.
- Revive exp restore and tick chains: done in R4 (2026-12-14).
- **`OpSoulMax` on a summon caster** refuses; Java dereferences a null `asPlayer()`. No summon carries it.

**`SkillPowerAdd` — done 2026-10-29.** `SKILL_POWER_ADD` is a real stat, fed by `SkillPowerAdd` (the ten R-weapon special abilities) and by a `DIFF` `PhysicalSkillPower`/`MagicalSkillPower` (none on this dist; `PER` still multiplies). It is added to the skill's power in `calcMagicDam`, `calcBlowDamage`, `PhysicalDamage` (after the abnormal power mod), `PhysicalDamageHpLink`, `PhysicalSoulDamage` and `EnergyDamage`. `PhysicalDamageWeaponBonus` and `PhysicalDamageSaveHp` read it too, but neither handler is ported yet.

### S8 — Class progression (2–3 weeks)
- 1st, 2nd and 3rd class change without the Interlude quests. Check how Salvation
  gates them (`ClassMaster.xml` and the remaining village_master scripts).
- **Awakening and dual class:**
  - The subclass/dual-class flow moves from `VillageMaster` to the Raina script.
  - Original-class tracking, dual skills and the revelation tree.
- **Other progression systems:**
  - Ability points.
  - Noble level.
  - Olympiad heroes from `SIXTH_CLASS_GROUP`.
- **Carried over from S4:** Java's `getAvailableSkills` and
  `getNextAvailableSkills` selection for `AcquireSkillList`.

**Class change goes through Salvation's quests (user, 2026-10-29).** Quests stay deferred except these. Most class quests run through an instance script, so they come with the instance framework they need. The instance owners below are taken from each instance script's quest imports:

| Class | Quest | Instance |
|---|---|---|
| 1st | Q10331 Start of Fate | Labyrinth of Belis (178) |
| 2nd | Q10360 Certification of Fate | none: open-world Wastelands |
| 3rd | Q10341–10346 Day of Destiny (`ThirdClassTransferQuest`) | Evil Incubator (185) |
| 4th | Q10338 Seize Your Destiny, `AwakeningMaster` | Harnak Underground Ruins (195) |
| Ertheia | Q10751–10753 Winds of Fate | Fortress of the Dead (254, Q10752), Chamber of Prophecies (255, Q10753) |

Sub-slices, in order:
1. **Instance framework:** the full template (conditions, door `openStatus`, `respawnTime`, `<time duration>`); `InstanceScript.enterInstance` (enter group, conditions, world cap, already-in-another-instance and re-entry checks); `finishInstance(delay)` and the duration timer.
2. **Script hooks the instances use:** move-finished, zone enter/exit, level changed, NPC death whatever the killer, timers bound to an NPC and player (one-shot and repeating), movies, NPC follow and move-to.
3. **1st class:** Labyrinth of Belis and Q10331, including the tutorial question mark and popups.
4. **2nd class:** Q10360 in the Wastelands.
5. **3rd class:** Evil Incubator, `ThirdClassTransferQuest` and Q10341–10346.
6. **Awakening:** Harnak Underground Ruins, Q10338 and `AwakeningMaster` (`RequestChangeToAwakenedClass`).
7. **Ertheia:** Fortress of the Dead, Chamber of Prophecies and Q10751–10753.
8. **Retire the Interlude chain:** village-master change scripts, path quests, trials and sagas (with S9).

**Instance framework (sub-slice 1) — done 2026-10-29.**
- **Template:** `<time>` keeps Java's -1 defaults (never ending, never emptied out); `<enter>` has its FIXED/RANDOM/NONE type and every location; each door keeps its `<openStatus>` override; each spawn line keeps its `respawnTime`; `<conditions>` are read with their params.
- **`enterInstance`:**
  - An allowed player re-enters their own world; a different template gets SM 2105.
  - The enter group follows Java's group mask.
  - `Level` is checked (SM 2097), unless the player is a GM.
  - The world cap is checked (SM 3148), and so is "already allowed elsewhere".
- **Lifetime:**
  - `setDuration`/`cleanUp` send SM 2107 at five and one minute, then destroy.
  - `finishInstance(delay)` resets that clock.
  - A zero duration or empty time tears the world down when it empties.
- **Spawns:** an instance spawn line with `respawnTime` respawns into its own world. Instance spawns now send `NpcInfo`; before, a group spawned mid-instance (Frintezza's rooms) was never shown.
- **Scripts:** `QuestCtx` gets enter, status, params, spawn groups, single spawns, doors, finish and the NPC lookups.

**Gaps found while porting it:**
- **Entry conditions other than `Level`** refuse entry and log; none of the class-quest instances declares one.
- **`<reenter>`** has no store yet: no `character_instance_time`, no `C1_MAY_NOT_RE_ENTER_YET`.
- **`<time eject>`, `<misc>`, `<rates>`, `<removeBuffs>` and `<parameters>`** are still unread.

**Script hooks, first half (sub-slice 2) — done 2026-10-29.**
- **`getTimers()`:** a per-script `TimerExecutor` (`quests::timers`), keyed by event, NPC and player.
  - One-shot and repeating timers; adding the same key replaces the pending holder.
  - `cancelTimer` and `hasTimer` work as in Java.
  - NPC decay and player logout stop the task but keep the holder, as Java's `stopTimerHolders` does.
  - `StatSet` params and `onTimerCancel` are not ported; no class-quest script uses them.
- **`onMoveFinished`** fires for every NPC arrival, whatever its AI.
- **`onEnterZone` / `onExitZone`** fire on edges for players, tracked per zone a script listens on. Player logout exits them.
- **`ON_CREATURE_DEATH`** on an NPC fires whatever the killer, right after the dead flag is set.
- **`ON_PLAYER_LEVEL_CHANGED`** fires from the exp paths (`addExp`/`removeExp`, death exp loss, `//set_level`); a class or subclass switch does not fire it.
- **Fix:** zone `minZ`/`maxZ` are swapped into order for NPoly and Cuboid zones, as Java's forms do. Belis' damage zone (12014) is written the wrong way round and could never contain anyone.

**Script hooks, second half (sub-slice 2) — done 2026-10-29.**
- **`FriendlyNpcAI`:** a `FriendlyNpc` used to run no AI at all; it now thinks.
  - `thinkActive` attacks the most hated once the spawn calm runs out; it never scans.
  - `thinkAttack` swings at the stored target, with the crowd shuffle and the archer back-off.
  - It ignores playables' and other friendlies' blows. A monster's blow is hated but not answered at once.
  - Monsters may now target it (`FriendlyNpc.isAutoAttackable`).
- **Normal follow:** `startFollow(target)` re-closes to a fresh 50–100 every second and gives up past 3000. Any intention other than ATTACK stops it.
- **Script orders on `QuestCtx`:**
  - Follow, move-to (refused while casting, aborts the swing), run, heading and `broadcastInfo`.
  - `addDamageHate`, `reduceCurrentHp` and `doDie` between NPCs.
  - Display effect, `applyEffects` from an NPC, and `playMovie`. Movies and display effects were GM-only before.

**Gaps:**
- `disableCoreAI` is not modelled; Belis only sets it on a Folk, which has no AI.
- Java's IDLE intention maps to ACTIVE when a follow gives up.

**`Script` bypass — done 2026-10-29.** Salvation has no `Quest` bypass verb. `ScriptLink` (`Script`) replaces it, and 1,731 dist htmls use it.
- The router, the quest chooser's buttons, and the links that `CastleChamberlain`, `ClanHallManager` and `ClanHallAuctioneer` build now say `Script`.
- An event (`Script <name> <event>`, bare or `npc_<id>_`) follows `processScriptEvent`. It goes to the last folk NPC within 2D interaction distance, else to the last quest NPC (`_questNpcObject`, now its own component), else nowhere. The bypass's own NPC id plays no part.
- The tutorial window still routes `Quest <name> <event>` with no NPC. Only the Interlude Q255 uses that, and it leaves with the Interlude chain.
- `TutorialShowQuestionMark` now carries Salvation's mark type.

**First class transfer (sub-slice 3) — done 2026-10-29.** Start of Fate (10331) and the Labyrinth of Belis (instance 178) are ported.
- Q10331: Sebion starts it and opens the Labyrinth. Nemertess' death sets cond 2. Sebion then gives Saril's Necklace and the race's cond, and the race master's `classChange` changes the class and pays out. A class off the player's tree goes to `handleIllegalPlayerAction`.
- From level 18, login and the step onto 18 show question mark 10331 (unless `DisableTutorial`); its click opens the race popup.
- Belis: all four rooms, the officer's follow, move-to orders and lines, the attacker waves, the zone shock, both movies, and the instance failing when the officer dies.
- New `QuestCtx` helpers: say, delete and script value on any NPC; `with_other_quest`; `player_name`; `punish_illegal_action`.
- A deleted NPC's `npc_instance()` still names the instance it was spawned into, as Java's `_instance` does. Nemertess' 30 s timer depends on this.

**Gaps:**
- NPC spawns never play the summon animation (`isSummonSpawn`). Belis' attackers use it.
- An NPC's own target (`npc.setTarget`) is not modelled. Belis aims the officer at the generator with it, but the hate does the real work.

**Second class transfer (sub-slice 4) — done 2026-10-29.** Certification of Fate (10360) is ported. It needs no instance.
- The race masters start it once the player is 38, not Ertheia, and has completed Q10331 (else `restriction.html`). Humans and Elves have a mystic master and a fighter master each (`isRightMaster`).
- Renfad, Joel and Schuazen send the player after Regenerated Kanilov, Regenerated Poslof and Sakum, who spawn in the Wastelands. Schuazen plays `ExShowUsm` 4. Sakum drops the Shine Stone, and Selon then sets the race's cond (8–15).
- `classChange;<id>`: Java punishes only a class the current one descends from, or a cond under 8. Any other class goes through, the port included. The payout is 461,880 adena, potions, shots, Paulina's set, 2.7M exp, and multisell 718.
- Question mark 10360 shows on login from 38 and on the step onto 38, to `SECOND_CLASS_GROUP`. Unlike Q10331, Java checks neither `DisableTutorial` nor, on level-up, the quest state.
- New: `ExShowUsm`, `class_names::{class_name, is_mage}` (Java's `PlayerClass.isMage`, which is not `MAGE_GROUP`), and the `QuestCtx` helpers `is_mage_class`, `show_usm`, `show_multisell` and `show_npc_chat_window`.

**Third class transfer (sub-slice 5) — done 2026-10-29.** Day of Destiny (10341–10346) and the Evil Incubator (instance 185) are ported.
- `ThirdClassTransferQuest` and its six race subclasses are one `DayOfDestiny` with the master, race and id per quest. The master starts it from 76 for the race's `THIRD_CLASS_GROUP` (`-11`/`-12` otherwise) and stores `STARTED_CLASS`. The Quartermaster sends the player for the race tag of each of the four Vanguards, with Java's `1 << (33166 - npcId)` bits (0, 31, 30, 29). `classTransfer` moves to the class's single next class, with the 5103 cast, SM 1606, social action 3, the payout and 42M exp, and a repeatable `exitQuest`.
- Mark 101 shows from 76 on login and level-up (`DisableTutorial` respected), shared by the six quests, each opening its own race's invitation.
- Evil Incubator: the briefing, the two officers picked (the rest within 1000 of Adolph leave), waves 1–6 as each is cleared, the pause and the class pendant, waves 8–15 every 20 s, the class's Death Wound with the earthquake, and Adolph's Scroll of Escape. `managerWorldAttack` sends the friendly NPCs around the player at the monsters.
- **Deliberate difference:** Java's `SPAWN_WAVE` and `WORLD_ATTACK` timers carry no NPC or player, so all Evil Incubator worlds share one key and a second world's timer cancels the first's. The port puts the world id in the event, so each world keeps its own.
- New: `SkillTreeData::next_classes`, `ExShowScreenMessage`'s effect flag, and the `QuestCtx` helpers `with_player_quest`, `instance_first_player`, `instance_screen_message_npc_string`, `instance_earthquake`, `visible_npcs`, `npc_is_friendly`, `npc_is_attackable_class`, `npc_attack_desire`, `npc_teleport` and `broadcast_social_action`.

**Awakening (sub-slice 6) — done 2026-10-30.** Seize Your Destiny (10338), Harnak Underground Ruins (instance 195) and the `AwakeningMaster` script are ported.
- **Q10338:**
  - Cellphine starts it from 85 for `FOURTH_CLASS_GROUP`. An Ertheia gets `-08`, a Judicator or an active subclass nothing, anything else `-07`.
  - Cellphine sends her `-01.htm` as a plain chat window, as Java does.
  - Hadel sets cond 2 and opens Harnak. The Wraith's death sets cond 3.
  - Hermuncus gives the Scroll of Afterlife and 400 Steel Door Guild Coins, and exits the quest (repeatable). His `TELEPORT` goes to the Reliquary with movie 55.
- **Harnak:**
  - First room: the eight guards are called up in turn. Striking out of turn sets status 0 and turns the room on the player.
  - Second room: three waves of the player's category monster (`MOB_CATEGORY`), with the Maximum Defense source on the third.
  - Third room: the opening movie and the Wraith's room with the Light Heal source. The Wraith's on-screen lines at 80/60. At 50 the seals, their guards, `ExSendUIEvent` and a 60 s fail clock.
  - On failure: `removeNpcs`, movie 48 and `finishInstance(0)`. On success: movie 47 and Hermuncus 25 s later.
  - Java's timers key on name, NPC and player. The port's quest timers key on name per player, so the NPC id goes into the name (`event#npc`).
- **`AwakeningMaster`:**
  - `awakening` checks the scroll, level above 84 and `FOURTH_CLASS_GROUP` (`-no.htm`), then the master's category (`-no_class.htm`), then sends `ExChangeToAwakenedClass` (a Female Soul Hound gets Feoh Soul Hound). An Ertheia's first talk is `ertheia.html`; Q10472's branch came with the quest (2026-12-19).
  - The client's `RequestChangeToAwakenedClass` (ex 0xA2) fires a new global hook, `on_change_to_awakened_class`. It applies Java's gates (subclass, level, hero or unclaimed hero, inventory under 80%, mounted or transformed), spends the scroll and moves the class.
  - Payout: SM 1308, social action 20, the `SIXTH_*_GROUP` power item and two Chaos Pomanders.
  - Skills: `cleanSkillUponAwakening` keeps the class's own max-level entries, `removeSkill` and awakening-save ids, alchemy skills and any inventory item's skill, and removes the rest with their shortcuts. The race skill tree is added, and `ExShowUsm` 10 follows 10 s later.
- **Java quirks kept:**
  - The Seal Control Device is registered for first talk, but the script has no `onFirstTalk`, so a click shows nothing and `activate_seal` cannot be reached. Only the Wraith's death frees Hermuncus.
  - `seal_say` never advances its counter, so each seal repeats its 50-seconds line every 10 s.
- **New:**
  - Packets: `ExChangeToAwakenedClass`, `ExSendUIEvent` and `NpcSay` with a chat type.
  - Instances: `instances::remove_npcs`.
  - Skill trees: `SkillTreeData::{kept_upon_awakening, race_skill_tree}`.
  - `QuestCtx` helpers: `start_quest_timer_on`, `npc_say_typed`, `send_plain_html`, `send_ui_event`, `send_change_to_awakened_class`, `instance_all_alive_npcs`, `remove_instance_npcs`, the awakening gates, `clean_skills_upon_awakening`, `add_race_skills` and `send_skill_list`.

**Gaps:**
- Dual class is not modelled, so `isDualClassActive` is always false: any subclass is refused, and the dual-class pomander never drops.
- The `CharacterConfig` default `maximum_player_level` is still Interlude's 81. The dist's `Player.ini` sets 110 in production; the awakening tests set it themselves.

**Ertheia (sub-slice 7) — done 2026-10-30.** Winds of Fate (10751–10753), the `MysteriousWizard` AI, Fortress of the Dead (instance 254) and Chamber of Prophecies (instance 255) are ported.
- **Q10751 (first class):**
  - Navari starts it from 38 for an Ertheia in `FIRST_CLASS_GROUP`. A fighter goes to Katalin and a mage to Ayanthe, then both go to Raymond.
  - Five skeleton kills (`KillCount`, shown in the kill log) bring Telesha beside the last one: 30 s, summoned by and titled with the killer. Her `SPAWN_WIZZARD` replaces her with the wizard. The wizard's cond 6 page gives the second relic.
  - Katalin makes a Marauder, Ayanthe a Cloud Breaker.
- **Q10752 (second class):**
  - Katalin or Ayanthe start it from 76 once Q10751 is done. Java reads Q10751's state unguarded, so without one the talk shows nothing.
  - Karla, Siegmund, Lombert, the wizard, the tombstone (the ghost spawns on every click) and the ghost lead to the bookshelf, which enters Fortress of the Dead.
  - The fortress sets cond 9. Karla's `checkClass` then sends the player to Ayanthe (Stratomancer) or Katalin (Ripper).
- **Q10753 (third class):**
  - Katalin or Ayanthe hand over the Prophecy Machine.
  - The Nebulite drops: a roll above 50, three of each, with a three-entry kill log.
  - The urn brews the regeant. Hardin and Icarus lead to Athrea's 180 s hunt: sixteen boxes, 35% per box, four belongings for cond 10. Her next talk hides the timer and deletes the boxes she can see within 1000.
  - Gereth sends the player into the Chamber. Navari makes an Eviscerator or a Sayha's Seer, with the story-quest buff (`StoryQuestRewardBuff`, skill 27580).
- **Tutorial:** from each quest's minimum level, login and level-up show its letter and question mark (`DisableTutorial` respected). The mark plays the side's `Npcdialog1` voice and opens the popup. The popup's `Q1075x_teleport` refuses during any siege, in a party, in an instance, in combat, transformed or dead. `Q1075x_close` re-shows the mark.
- **Fortress of the Dead:** the last vampire brings Von Hellman. His death plays `ERT_QUEST_A` and brings Kain. Kain's talk spawns the wizard, whose page fires `endCinematic`: Q10752 cond 9 with Kain's fragment, `ERT_QUEST_B`, and `finishInstance(0)` 25 s later.
- **Chamber of Prophecies:**
  - Kain's `teleport` brings the helpers. A 7 s `CHECK_STATUS` loop walks statuses 0–5 through the four rooms, with the helpers' lines, voices, follow and attack orders.
  - `SEY_KAIN_4` spawns the Grail and opens door 4. `CLOSE` shuts it once the player is within 390 of the Grail.
  - The Grail's page gives the Atelia (USM 15). The wizard's last page sets status 6, and Kain's `exit` sets cond 17 (SM 2106) and finishes the world 3 s later.
  - Its timers keep Java's `QuestTimer` identity (name, NPC, player) and refuse a live duplicate.
- **Java quirks kept:**
  - Q10752 shows no page for most cond-advancing events (they are missing from its echo list).
  - `OPEN_DOOR1` / `OPEN_DOOR2` cancel the helper's `ATTACK` / `ATTACK1` with Kain as the NPC, so they cancel nothing.
  - Q10751's `onFirstTalk` wizard branch is unreachable, since only Telesha is registered.
- **Framework changes:**
  - **First talk fans out to every listener, as Java's does.** Before, a second script claiming an NPC was dropped with a warning. No NPC was claimed twice before this slice. The wizard now has two listeners: `MysteriousWizard` and `ChamberOfProphecies`.
  - `ON_PLAYER_BYPASS` is a new global hook, `on_player_bypass`, fired for every `RequestBypassToServer` command before routing.
  - `getNpcLogList` is a new trait method, `npc_log_list`. After each kill of a registered monster, `ExQuestNpcLogList` is sent while the list is non-empty and the killer holds the quest.
- **New:**
  - Packets: `PlaySound` type 3 (`play_voice`) and `ExQuestNpcLogList`. SM 2106.
  - Instances: `instances::despawn_group`.
  - Config: `GeneralConfig.story_quest_reward_buff`.
  - `QuestCtx` helpers: `add_spawn`, `npc_location`, `set_npc_summoner` / `npc_summoner` (`SummonerRef`), `set_npc_title`, `instance_template`, `instance_alive_monsters`, `despawn_instance_group`, `instance_show_usm`, `npc_is_attacking`, `npc_set_active`, `can_see`, `give_story_quest_reward`, `play_voice`, `send_sm_int`, `is_transformed`, `is_in_party`, `has_attack_stance` and `any_siege_in_progress`.

**Gaps:**
- `ON_PLAYER_ITEM_ADD` has no hook. Q10753's listener on Athrea's belongings runs inline in `open`, where the item lands. That is the only place the item is given.
- `setCanReturnToSpawnPoint(false)` on the Chamber helpers is not modelled.
- `clearHtmlActions(TUTORIAL_HTML)` has no counterpart, because bypasses are not validated against sent htmls.
- The kill log is only sent after kills. Java also sends it when the quest window opens.

**Retire the Interlude chain (sub-slice 8) — done 2026-10-30.** Salvation ships none of these scripts, so their Rust ports and tests are gone:
- **Village-master change scripts:** `DarkElfChange1`, `DwarfChange1`/`2`, `ElfHumanChange1`/`2`, `OrcChange1`, the shared `Change2` (Orc and Dark Elf) and `FirstClassTransferTalk`. Salvation's `village_master` keeps only `AllianceMaster`, `ClanMaster`, `ProofOfCourage` and `ProofOfJustice`; the AllianceMaster tests moved to `quests_tests/alliance_master.rs`.
- **Path quests:** Q401–Q418.
- **Trials, testimonies and tests:** Q211–Q233, plus Fate's Whisper (Q234) and Mimir's Elixir (Q235).
- **Sagas:** Q070–Q100 and the shared `saga` engine (`_SagaShared`).
- **Kept:** Q210 Obtain a Wolf Pet and Q420/Q421 Little Wing, which Salvation still ships.
- **Tests moved:** the two quest-window probe tests leaned on Q404. They now run on Salvation quests: Katalin's Winds of Fate trio for the drop of a quest with nothing to say, and Sebion's Q10331 cond 2 talk for the inert probe.
- **Fix found on the way:** `Quest.getAlreadyCompletedMsg` reads `data/html/alreadyCompleted.html` on Salvation. The port still read Interlude's `alreadycompleted.htm`, which the dist lacks, and always fell back to a hard-coded line.
- **Dead code removed:** `echoed_page` (the change scripts' `onEvent` tail) and three test helpers only the retired tests used.
- **Left for S9:** `subclass::add_quests_ok` still checks Q234 and Q235 by name for the VillageMaster subclass menu; it goes with that menu. The Q214 entry in CUSTOM_DIST_DEVIATIONS.md is moot (the dist no longer ships the quest) and goes with S11.
- The suite lost 31 baseline failures with the deleted tests (106 → 75); nothing new fails.

**`AcquireSkillList` selection — done 2026-10-29.** `available_skills` now applies all of Java's filters: no autoGet or forgotten-scroll entries, none of the class's `<removeSkill>` cache, no level above the skill's highest loaded one, and, for an awakened learner, only the class's own entries plus its awakening-save skills. `next_available_skills` lists every next level from `getMinLevelForNewSkill` up to `PLAYER_MAXIMUM_LEVEL`. Both end with the known-skill unlearn pass. The list is empty while transformed.

**Gaps found while porting it:**
- **`hasReplacedSkill`** has no counterpart; only `ReplaceSkillBySkill` feeds it, and that effect is not ported.
- **Dual class** is not modeled, so an awakened Ertheia never counts as awakened in the selection.
- **Java's list order** comes from a `HashSet`; the port keeps tree order.

### S9 — Removals (parallel with S6–S8, 1 week)
- **Deleted from `main`** (D3; the code stays on `interlude`):
  - Lottery
  - Mob groups (`//mobgroup`)
  - Soul-crystal absorb
  - Race village masters and their subclass menus
  - Classic clan reward and hunting points
  - `global_tasks` (fold its work into the daily reset)
  - `PlayerCondOverride`
  - The item-grade condition
- **Tables:** drop `lottery`, `global_tasks` and `custom_teleport` in a migration.
- **Census tests:** update `persistence_census` and `deferral_markers_match_the_recorded_inventory` in the same commits.
- **Scripts:** retire the remaining Interlude quest modules with no Salvation counterpart. The class chain (`_SagaShared`, the change scripts, paths, trials and sagas) went in S8 sub-slice 8.

**Lottery and the three tables — done 2026-10-30.**
- The Lucky Lottery is gone: its engine, state, scheduler tasks, `Loto` bypass, number-pick component, config fields, SMs 784/930, and its DB loads and writes. The Monster Race keeps the item-stamp helper the two shared, renamed `set_ticket_fields`.
- `m20261030_000001_drop_interlude_tables` drops `lottery`, `global_tasks` and `custom_teleport`, none of which Salvation's SQL has; `down` recreates them empty. Their entities are gone. `global_tasks` was never written by the port, so its census entry goes too.
- `paperdoll_37`'s migration test rolled back one step, assuming it was the last migration; it now rolls back from its own position.

**Mob groups — done 2026-10-30.** `//mobmenu` and the `//mobgroup_*` commands, `MobGroup`/`Controllable`, `World.mob_groups` and the controllable-mob AI branch are gone. Salvation has no `MobGroup`, `ControllableMob` or `ControllableMobAI`, so the `ControllableMob` NPC type is dropped from the spawnable and monster lists too.

**Soul-crystal absorb — done 2026-10-30.** Salvation has no `LevelUpCrystalData.xml`, no absorber list on `Attackable` and no Q350; its crystals are the ensoul system (S10). Q350 Enhance Your Weapon, `SoulCrystalData` (already loaded empty), the `Absorbers` component, the `QuestCtx` absorb helpers and the registry's soul-crystal NPC parameter are gone. One `TODO(salvation)` marker went with them.

**Race village masters and the subclass menu — done 2026-10-30.** Salvation's `VillageMaster` has no race subclasses and no `Subclass` verb; it keeps only the clan and alliance verbs.
- The six `VillageMaster*` race types are gone from the spawnable list, and the village-master checks match `VillageMaster` exactly.
- The `Subclass` bypass and its menu are gone, together with Interlude's subclass rules behind it: the level-75 gate, `getAvailableSubClasses`, and the Q234/Q235 check (`checkQuests`).
- Kept: `add_subclass`, `set_active_class` and `set_class_id`, which the admin commands and class quests call, and `modify_subclass` (`Player.modifySubClass`), which Salvation's Raina will call. `AltSubClassWithoutQuests` is still loaded, as in Java; Raina reads it (R1b).
- `SubclassFloodProtector` stays loaded; Java no longer calls `canChangeSubclass`.
- **Gap (closed 2026-12-14 by R1b):** until Raina (`ai/areas/TalkingIsland/Raina`) was ported, there was no in-game way to add or change a subclass.

**Classic clan reward and hunting points — done 2026-10-30.** Nothing to delete: the port never implemented `ClanReward.xml`, and Salvation has no clan reward code. Two notes that described it were reworded: the `onlinetime` census entry, and `ClanVariablesStoreInterval`, whose Salvation keys are the clan mastery and development points (S10).

**`global_tasks` folded into the daily reset — done 2026-10-30.** The table went with the lottery migration. Interlude's only global task left in the port was `TaskBirthday`; it now follows Salvation's `events/CharacterBirthday`, which listens on `ON_DAILY_RESET` and checks the day 24 hours back and today. A day missed while the server was down is no longer caught up, and each anniversary is checked by two consecutive resets, so a character gets two gifts; both are Java's behaviour.
- The daily reset's docs now name Salvation's `DailyResetManager`.
- **Gaps:** Salvation's boot catch-up (run `onReset` when today's 06:30 has passed and the stamp is older) is not ported, because the stamp and the clans load after the reset is scheduled. Nor are its daily skill and item resets, or the prime shop and attendance resets, whose systems are not ported. (The Ceremony of Chaos reset on the 1st came with R21.)

**`PlayerCondOverride` — done 2026-10-30.** Salvation has no override grid: every site that read `canOverrideCond(X)` reads `isGM()`, with the same config pairing as before (`GMSkillRestriction`, `GMItemRestriction`, `GMTradeRestrictedItems`, `SkillCheckGM`).
- The `Player.cond_overrides` bitmask, its ordinals, `//exceptions` and `//set_exception` are gone. Salvation has no `AdminPcCondOverride` either. Its `gm_menu.htm` still has an "Exceptions" button, which now does nothing, as in Java.
- `Action` and `AttackRequest` now let a GM target untargetable objects and target while targeting is disabled (`&& !player.isGM()`). The port never had this exemption.
- **Not changed, chat port:** Salvation's chat handlers add a jail gate with a GM escape to clan, party, alliance, petition and party-room chat, and let a whisper reply bypass the level gate (`getWhisperers`). The port still has Interlude's shape.
- **Not modelled:** `Player.isVisibleFor`'s same-party arm. A hidden player is described to GMs only.

**The item-grade condition — done 2026-10-30.** Nothing left to delete. `MaxEquipableItemGrade` and the buy-list filter went in S2 (`4be4f2df6`), and its config field and parser in the S1 cleanup. `ConditionPlayerGrade` was never ported; Interlude never builds one either.

**The remaining Interlude quests — done 2026-10-30.** 92 quest modules had no Salvation quest of the same number. They are removed with their tests:
- Q127 Fishing Specialist's Request
- the Q257–Q375 newbie and hunting repeatables
- the Ketra/Varka alliance and battle quests (Q605, Q606, Q611, Q612)
- Q619, Q628, Q634 and Q640
- Q10866
- the Q10993–Q11023 newbie chain

Every quest the port still ships has a Salvation counterpart under the same number and name. The code that only those quests used went too:
- the alliance, orc-amulet and newbie-chain engines
- the Ketra/Varka support NPCs (`KetraOrcSupport` / `VarkaSilenosSupport`), which Salvation does not ship and whose alliance marks came from Q605/Q611
- the `QuestCtx` shapes written for them and for S8's trials (`collect_capped`, `give_table_drop`, `award_once`, `swap_quest_item`, `accept_with_item`)
- the quest helpers in `quest_common` except the Olympiad gate

Four tests used a retired quest as a probe and were re-pointed:
- quest abort and the two champion quest-drop tests now run on Q623
- party kill credit uses a synthetic script, because no shipped script calls `getRandomPartyMember` any more

### S10 — Items and clans (3–4 weeks)
- **Items:**
  - Ensoul: `item_special_abilities`, the `stats/ensoul/*` data and the ensoul window bypass.
    *(Done 2026-10-30, parts 1–2.)*
  - Agathions: `AgathionData`, equip and the slot-count stat.
    *(Done 2026-12-06, parts 1–2.)*
  - The recipe craft model (`RecipeHolder`). This includes the p140 craft
    offerings and the `RequestRecipeShopMakeItem` manufacture-price check,
    whose fields are already sent by the client. *(Done 2026-12-06.)*
  - Carried over from S4:
    - Enchant item options (`EnchantItemOptions.xml`, item mask bit 4).
      *(Done 2026-12-06.)*
    - Ensoul and visual ids in the item block and the multisell/store reads.
      *(Ensoul done 2026-10-30. Visual ids and the visual armor sets done
      2026-12-06 with the appearance-stone system. The
      `SetPrivateStoreListBuy` line still drops its augment, element and
      visual tail.)*
    - The `MultiSellList` maintain-enchantment display: Java's fallback to
      the first unequipped ingredient, and the augment and elemental blocks.
      *(Done 2026-10-30, 3d63df090.)*
    - The crystallize effect, which the UserInfo crystallize byte reads.
      *(Done 2026-12-06: the `Crystallize` effect parses with its grade;
      `UserInfo` reads it off the known passive's level. Java's only other
      reader, `RequestCrystallizeItem`, uses the skill level, as before.)*
    - The premium (4th) henna slot.
      *(Done 2026-12-06.)*
- **Clans:**
  - `ClanLevelData` exp-based levelling. *(Done 2026-12-06.)*
  - Mastery and development points. *(Done 2026-12-06.)*
  - Clan shop. *(Done 2026-12-06.)*
  - Contribution. *(Done 2026-12-06.)*
  - The pledge V2 packets that go with these: 14 client and about 11 server.
    *(Done 2026-12-06, the two mission packets with `DailyMissionData`.)*

**Java quirks to fix (S10 clans, listed 2026-12-06; all fixed 2026-12-06).** From now on a Java bug is not kept as written: it goes on this list and is fixed. Status:
- [x] F1 Mastery set: the node lookup runs after the development-point check, so an unknown id gets the points refusal or ends silently. Look the node up first.
- [x] F2 Mastery skill switch-off is gated on the activation price and the prerequisite, and sends nothing. Switch off first, then send the updated `ExPledgeSkillInfo`.
- [x] F3 A mastery skill switch-off doesn't cancel its removal timer, which can then end a later activation early. Cancel that skill's timers.
- [x] F4 A timed mastery skill that expired while the server was down is never removed. Remove it at load.
- [x] F5 "Your clan develpment points are not sufficient." Fix the typo.
- [x] F6 Clan shop weight and slot checks multiply by a count-0 `TradeItem`, so they never check what is bought. Use the product count × lots.
- [x] F7 A clan-war death credits contribution to the victim. Credit the killer, as `ClanContributionRewardForEnemy` describes ("for killing enemy clan members").
- [x] F8 Removing any clan member deletes `CLAN_CONTRIBUTION`/`…_TOTAL` for every character. Delete the leaver's only.
- [x] F9 The weekly reset's offline half renames only `CLAN_CONTRIBUTION`: `…_TOTAL_PREVIOUS` is never set, and older `…_PREVIOUS` rows pile up next to it. Rewrite both previous keys per character.
- [x] F10 The reward claim counter never resets, though the refusal says "for this cycle". Reset it weekly.
- [x] F11 The contribution rank writes no scores for a cycle other than 0 or 1, which corrupts the packet. Treat any cycle but 1 as the previous one.
- [x] F12 Any clan member can rewrite the clan notice through `RequestExPledgeAnnounceSet`. Gate it on the leader, as the community board's notice edit is.
- [x] F28 `AbnormalTimeChange`'s `DEBUFF` mode walks `getDebuffs()` only, so Beat Extension (19507) and Divine Meditation (19428) — which name buff slots (the drums, `SONG_WEAPON`) and leave `mode` at its `DEBUFF` default — reset nothing. Fixed: with a slot list, `DEBUFF` resets every dispellable effect of those slots; with none (Reset 11783) it stays debuffs-only.
- [x] F29 `PlayerStat.getVitalityExpBonus` reads `getMul(VITALITY_EXP_RATE, RATE_VITALITY_EXP_MULTIPLIER)`: the config rate is only the default, so any `VitalityExpRate` buff replaces it. With the dist's ×2, a +30% Vital Stone makes vitality worth ×1.3, less than with no stone. Fixed as later chronicles have it: `getMul(VITALITY_EXP_RATE, 1) × rate`.
- [x] F30 `EnableCloak` keeps one `PlayerStat._cloakSlot` boolean that each carrier sets on start and clears on exit, so when two carriers overlap the first to end closes the cloak slot under the other. The port opens the slot while any `EnableCloak` is started.
- [x] F31 `FlyAway` divides by the effector–effected distance. An effected on the effector's own x/y makes it `0/0`, and `(int) NaN` throws it toward (0, 0) as far as geodata allows. The port leaves it in place.
- [x] F32 `CrystalGradeModify` keeps one `Player._expertisePenaltyBonus` that each carrier's `onStart` overwrites and each `onExit` zeroes, so with two Expertise Runes held the last one started wins and dropping either leaves no bonus. The port takes the highest started one.
- [x] F33 `PhysicalDamageSaveHp` cuts its damage to `curHp − maxHp·saveHp/100`, which is negative when the target is already under the line, and `PlayerStatus.reduceHp` takes `curHp − damage`, so Time Bomb heals a player standing under 10%. The port floors the cut at 0.
- [x] F34 `AddSkillBySkill.onExit` calls `removeSkill(addedSkill)`, which drops the skill whatever its level, so losing Guardian's Guidance takes Unbind itself away until the next login reads its level-1 row back. It also fires when no pump happened. The port records each raise and its exit restores the level from before, for its own raises only.
- [x] F35 `TrackLimitedSkill` keeps the Limit levels in fields of the effect object, one per skill template and so shared by every creature: a buff ending on one player raises the Limit from whatever level the last bearer anywhere started with. The port reads the bearer's own Limit.
- [x] F36 Celestial Protection's `DebuffBlock` is still up when its `onExit` re-applies Limit of Aeore from the caster, and `addActive` refuses a debuff from anyone else, so Celestial cast on another player never builds the Limit. The port re-applies as the bearer.
- [x] F133 `RequestRefineCancel` calls `reduceAdena(…, true)`, which already sends `YOU_DO_NOT_HAVE_ENOUGH_ADENA`, then sends it again itself. The port sends it once (R12e).
- [x] F134 `RequestPetUseItem` checks the **pet's** item reuse but stamps the **owner** after a successful use, so a pet item's reuse never holds. The port stamps the pet (R12f).
- [x] F135 `restoreItemReuse` sends `ExUseSharedGroupItem` for restored group items, but it runs inside `client.load` before `setClient`, and `Player.sendPacket` drops packets with no client: the client shows no group cooldown after a relog. The port sends them at enter-world (R12f).
- [x] F154 `RequestRegistBeauty` skips the hair's price when the hair is unchanged but charges the colour whenever one is sent, so a player changing only the face pays again for the colour they already wear. The port charges the colour only when the hair or the colour changes.
- [x] F155 `PaulinasSupportBox` destroys the box before it looks at the class, so a class no branch names (the D box's six base classes, an un-awakened Orc with the R box) loses the box and gets nothing. The port picks the rewards first and refuses the use, box kept, when there are none.
- [x] F156 `PaulinasSupportBox`'s C-grade branch gives an Orc mystic the light armor box with the staff, where D, A and S all give the robe. The port gives the robe.
- [x] F157 `SkillTransfer.onProfessionCancel` picks the pomander by the player's current class, not the cancelled one, so replacing a subclass took a Cardinal's own pomanders and left a cancelled Cardinal subclass's pomanders in the bag. The port uses the cancelled class.
- [x] F158 `//augment` writes the variation onto the worn item and only resends the item list, so the option's stats and skills stay off until a re-equip. An option id `OptionData` doesn't know leaves a null option that throws on the next read. The port takes the item off and back on around the change and refuses an unknown option.
- [x] F159 `//commands` and `//instancezones` read a missing `page=` as 1, which is `PageBuilder`'s second page, so the first page of each list could not be opened without typing `page=0`. The port starts at the first page.
- [x] F160 `//cam` demands 12 words, one more than the ten numbers its usage line names, and never reads the extra one. The port takes the ten numbers.
- [x] F161 A bare `//goto` keeps the whole command word as the name, misses its usage check and searches for an NPC called "admin_goto". The port prints the usage line.
- [x] F162 Deleting a `//zone_build` point redraws only the packets still needed. When the count drops below a multiple of ten, the old last packet stays on screen. The port erases it.
- [x] F163 The `//*olypoints` commands read their number with a bare `nextToken()` and throw when none is typed. `//olympiad_game` also pulls in a player who is already fighting in another stadium. The port prints the syntax line and refuses the fighter.
- [x] F164 `//setolypoints N` stores the old points minus N, and its range check `(points < 1) && (points > 1000)` can never hold. The port sets N and refuses anything above 1000.
- [x] F165 `//fcs` adds the first side's random damage multiplier to its pAtk where the second side multiplies by it, and a template id that doesn't exist throws on `new Monster(null)`. The port multiplies on both sides and shows nothing for an unknown id.
- [x] F166 `BoatGludinRune` announces the departure from Gludin for Rune with 1624, "We are now departing for Gludin Harbor", although 1629 says Rune Harbor. The port uses 1629. The "make haste" line at Gludin (1628) stays, because the client also gives it Gludin's text and there is no Rune version.
- [x] F167 Q10758's "Summon it, and do it right." button spawns another Windima (3 min) on every press, so a player can farm as many as they like. The port spawns one only when the player's last Windima is gone.
- [x] F168 Q10358's kill handler counts a Poslof as a Veelan Bugbear Warrior at cond 1, and at cond 3 sets cond 4 on any of the three monsters, so a Zombie Warrior stands in for Poslof. The port counts only the two hunts at cond 1 and only Poslof at cond 3.
- [x] F169 Q134, Q135, Q139 and Q141 credit a kill to a random party member on the right cond, then give the drop to the killer, who may not be on the quest; Q134, Q135 and Q141 also move the member's cond by the killer's item count. The port gives the drop to the member and counts the member's reports.
- [x] F170 Reward and step buttons that check no step: Q134's report and reward, Q135's reward, Q138's reward (any cond), Q139's chest and reward, Q140's crystal exchange and reward, Q141's hunt-skipping report and reward. A crafted bypass paid the reward right after the start. The port checks the step each button belongs to.
- [x] F171 Q10390's eight start buttons start the quest at any level, although the masters' pages refuse outside 40–45. The port refuses the start outside the range.
- [x] F172 Q744's start button and Enron's go-ahead button return no page, so the dialog closes without a word. The port shows the pages the buttons name.
- [x] F173 Q10771's hidden crusher keeps grinding until it vanishes five seconds later, so clicking it again ground more fragments and called three more Fragment Eaters from the one crusher. The port's crusher works once.
- [x] F174 Q10776's destroyed device wakes Narsides for anyone holding the quest at any step, and Narsides's two buttons answer any player, not only the one who woke him. When the enraged Narsides dies, his two-minute despawn timer still fires and clears the device's claim, even if another player has claimed it since. The port wakes him at cond 1–3, answers only his owner, and stops the timer at the kill.
- [x] F175 The choice of 184 or 185 at the end of 183 is broken both ways: Nikola's two buttons ask 184/185 to run an event for a player with no state, which their handlers drop, so nothing happens; and Nikola offers each only when *both* already have a state, so the talk never offers them either — while nothing stops a player from doing both. The Giant's alarm answers its first passcode page only to its owner and the other four to anyone on the step; its crushed recorder moves 184 whenever the player has any 184 state (a finished 184 leaves 185 stuck); its siren never plays (it looks up the player before it is set); and 184's Lorain names a broken-pieces page that does not exist (`30673-10.htm`, the file is `.html`). The port offers 184 or 185 after 183 while the other was never taken, opens its start page from the buttons, answers only the alarm's owner, moves the quest at memo 3, plays the siren from the device and shows the `.html` page.
- [x] F176 The start buttons of 183–191 check only that the quest is new (186 also the level and certificate), so a crafted bypass starts 186 without 184, 187 without the certificate, 188–191 without their prerequisite quests, and any of them under level. The port's buttons check what the start NPC's offer checks. The same holds from batch 14 on (745, 10398, 10399, 10707, 10708, 10780, 10781; 747, 10402, 10403, 10709, 10783, 10784). Since 2026-12-20 the quests ported before that are gated too, the Interlude ones included (some seventy scripts; 110, 620, 10391, 10753 and 10776 also gave their items on every press, and 10338 set a quest under way back to its start).
- [x] F177 Q745's Kelios answers his go-ahead button at any step, so pressed again at the last step it sends the quest back to the hunt. The port takes it at the first step only.
- [x] F178 Two buttons that live on a field NPC act on whatever NPC the player last talked to: Q10707's warning-fire button deletes that NPC (Leo, if sent by hand next to him) and calls a vengeful spirit, and Q10708's Barrier Enforcer key wakes the five monsters at it (Bacon, say). The port answers each only at its own NPC. Q10709's magic circle control device does the same (it replays Akum's memory at whatever NPC the player last talked to).
- [x] F179 Q10783's reward button checks no step, so Novian pays right after the start. The port pays at the second step.
- [x] F180 Q482 cannot be finished. Rieyi offers nothing to a player without a state; the hunt counts only before Kyuori's go-ahead, each monster kind on its own, and never reaches its last step (the check for ten sits inside the branch for fewer than ten); Kyuori's waiting page reads one kind's count; at the last step her talk shows the reward page without the reward, and her reward button checks no step. Rieyi's "once a day" and offer pages are swapped, and her buffs land on herself. The port: Rieyi offers the quest, ten kills of any kind count after the go-ahead, Kyuori pays at the last step only, and the buffs go to the player and their summons.
- [x] F181 Reward and step buttons that check no step: Q10353's Kyuori pays right after the start and her go-ahead sends a finished hunt back; Q483's Ende pays the experience right after the start. The port takes each at its own step.
- [x] F182 Q371: Reva's start button checks nothing, Patrin offers the quest too, and the ghosts drop urns and porcelain for a player who only opened the offer. The port starts at Reva from level 59 and drops for a started quest only.
- [x] F183 Q136: every step button checks no step — Hardin's last button pays the transformation book and adena right after the start, his order button hands out orders at any step, and the go-ahead buttons of Hardin, Errickin and Clayton move the quest from anywhere. The port takes each at its own step.
- [x] F184 Q115's ice sculptures: the first one's "already visited" check is always true (`ex % 2 <= 1`), so a second talk marked it again and the record read as if another sculpture had been seen; the third one's "leave the piece" button checks a different pair from its page (12 for 10), doing nothing for one pair and marking the sculpture twice for another; and Misa, Kier and the sculptures offer Rafforty's start page, whose button then starts the quest there. The port checks each sculpture's own bit, takes the pairs its page offers, and starts at Rafforty only.
- [x] F185 Q648: Rafforty's start button checks nothing (his page asks for level 53), and his "ask" and "later" buttons read a player who never took 115 as one who finished it, unlike his talk and the rest. The port checks the level and reads 115 one way.
- [x] F186 Q386: Romp's start button checks nothing (his page asks for level 58); the board buttons read a board never dealt, which throws; two of his pages are named with the wrong extension (`30843-09a.html`, `30843-09.htm`), and the rules page's back button names a page that does not exist, so the dialog went blank. The port checks the level, ignores board buttons without a board, and shows the pages the files hold.
- [x] F187 Q663: Java keeps Wilbert's card game — both cards and the win streak — in fields of the one quest object, so every player on the server shares one game: one player's wins count for another's prize. The draw buttons never check that the game was paid for, so the real game and the 800-adena practice game could be played for nothing. The port keeps each player's game in their quest state and deals only in a paid game; the start button checks level 50 (F176).
- [x] F188 Q618: a kill gives the vacualite ore to a party member on cond 2 but checks the killer's ore count against the fifty, so a member could gather past fifty while the killer had fewer — and Hilda, who smelts exactly fifty, then never would — while a killer holding fifty stopped everyone's ore. The port counts the member's own ore.
- [x] F189 Q627: the Mysterious Necromancer's two reward buttons check neither the cond nor the Gem of Saints and end the quest, so a player could start, press one for 6,400 adena and 28 cokes (or a low-grade armor piece), start again and repeat without end; the seal button skipped the cond too. The port pays only on cond 4 with the gem and seals only on cond 2.
- [x] F190 Q10710: Java names the Life Energy Repository 33961, which is 10709's Magic Circle Control Device; the repository is 33962, whose page carries the quest's "action" button. So the repository was not the quest's NPC and the control device listed a quest it had nothing for. The port uses 33962 and takes "action" only from it.
- [x] F191 Q10787: the suspicious box's search button checks nothing about where it is pressed, so a player could press it at Shuvann again and again, each press a 30% chance at the missive, without going near a box. The port searches only at a box.
- [x] F192 Q17, Q16: three of 17's four altars answer a missing Blood of Saint with 16's page (`31512-03.html`), which is not in 17's folder, so the dialog went blank; and both quests' start buttons give the bloods or crystals on every press, checking nothing. The port shows each altar's own page, checks level and the previous quest (15, 17), and gives the items once.
- [x] F193 Q748: Paterson's accept button and Shuvann's go-ahead button do their work but return no page, so the dialog just closed. The port shows the pages the buttons name; the start checks 61–64 and the main class (F176).
- [x] F194 Q10790, Q10791, Q10792, Q10794: buttons that act without checking where or when. 10790 and 10791 pay out on any button at the last step and 10790 shows the reward page at any other step. In 10791, a Suspicious Cocoon broken after the captain fell sets the quest back to cond 2 and calls another captain and Kain, even after the quest is done, and "thank" deletes whatever NPC the player is talking to. 10792 shows its scroll and reward pages at the wrong step without doing anything. In 10794, the Tombstone's button gives the Old Jewelry Box and moves the quest to cond 4 at any time and from any NPC. The port pays only on the reward button, calls the captain only before it falls, deletes only Kain, shows no page at the wrong step (as 10789 does), and gives the box only at the Tombstone, after the hundred kills, once. The starts check level, race, class and the previous quest (F176).
- [x] F195 Q10417: the reward pays exp only when `getLevel() > MIN_LEVEL`, so a level 70 player, inside the quest's own 70–75 range, finished it with no exp; every sibling quest uses `>=`. The port pays from 70.
- [x] F196 Q762, Q763: 762 lists the Requiem Priest (21599) twice in its kill ids, and Java registers one kill listener per listed id, so each Requiem Priest killed ran `onKill` twice: two 15% rolls for a Monster Bone or Blood. In 763, Janitt's go-ahead button (`33851-03.html`) sets cond 2 with no check of the NPC or the step, so pressing it with both bags full set the quest back from cond 3; and Andrei answers a quest in progress with `31292-04.html`, which does not exist (the reminder is `31292-04.htm`), so the dialog went blank. The port lists the priest once, takes Janitt's button only at Janitt at cond 1, and shows `31292-04.htm`.
- [x] F197 Q119, Q488, Q10273: in 119, coming back to the Nameless Spirit without the Antique Brooch ends the quest with `exitQuest(false)`, which marks it completed, so it can never be taken again, though the page says to try again once the brooch is found; the port drops the quest (`exitQuest(true)`). 488's Adventurer answers cond 2 with the hunting reminder (`32327-05.html`) instead of the "take them to Dolphren" page (`32327-06.html`) that 476, 485 and 489 show. 10273's falcon and owl buttons apply the bird form with no state check, so a player could take either form at will after the quest was done; the port offers them only while the quest runs.
- [x] F198 Q10427: a player who had not finished 10426 is turned away with `33853-09.htm`, Hansen's page from the Varka chain, which is not in 10427's folder, so the dialog came up blank; the port shows Lugonnes' own `33852-09.htm`.
- [x] F199 Q10527: a player under 76 or over 80, or who had not finished 10526, is turned away with `33852-00a.html`, but the folder has only `33852-00a.htm`, so the dialog came up blank; the port shows `33852-00a.htm`, as 10528 does for the same refusal.
- [x] F200 Q10370, Q10371, Q10372, Q491: buttons with no state check. 10370's Andrei and Gerkenshtein buttons move the quest on from any step, so a player could skip from the master straight to the ashes. 10371's and 491's reward buttons pay from any state, and pay again on every press once the quest is done. 10372's report button skips the essences, and its `giveReward_<id>` gives fifteen of whatever item id the bypass names. The port takes each button at its own step and pays 10372 only in the six stones its page offers. 10371, 10372 and 491 also refuse low levels with `no_level.html`, which their folders lack (`no_level.htm`).
- [x] F201 Q61, Q764, Q765, Q901: 61's Eindburgh makes whatever class is active a Judicator, so a player who switched to a subclass after starting lost that class; the port transfers only an active Inspector. 764's and 765's first talk after the daily reset sets the quest back to created and then shows the no-quest page, so it could only be taken on a second talk; the port offers it at once. 901's four totem buttons pay from any state, and again on every press after the day's run; the port pays once, at step 2. After 901's reset an under-level player is sent to `32049-02.html`, which the folder lacks (`32049-02.htm`).
- [x] F202 Q254, Q455, Q492, Q645, Q902: who gets a kill. 254 gives a dragon's skull to every party member on the quest wherever they stand; the port, like the other party quests, takes those in `AltPartyRange`. 455 drops its baby dragons for anyone holding the quest in any state, finished ones included, and moves their cond; the port gives them only while the quest runs. 645 picks a party member on the quest but gives the item to the killer, who might not hold it, and moves the member's cond on the killer's count; the port gives it to the member picked (as F58). 902 counts any of its seven bosses for any route, or before one is chosen, so the dearest pay comes from the cheapest pick; the port counts the chosen route's bosses only. 492 ends as a daily, but Zenya never sets it back to created, so it can be done once; the port offers it again after the reset, as the other dailies do.
- [x] F203 Q192–Q197: plain events and repeat presses. 192's `back` teleport, 193's `heal` and `despawn`, 196's `DESPAWN` and 197's `despawn` were plain events, so a hand-made bypass teleported the player to Giran from anywhere or deleted NPCs; the port runs them only as timers. 193 and 197 spawned another Shilen's Evil Thoughts on every press of the fight button (only the talk asked whether a fight was on), and in 193 each came with a heal loop of its own that went on for good when the monster left without dying; the port runs one fight at a time and ends the heals with it. 194's frog, Tess and Kuta handed over their items to a player out of disguise (their talk asks for the disguise, their buttons did not); the port asks it there too. 196's merchant buttons worked from any NPC, so `32584-05.html` pressed at Iason deleted Iason, and they worked for any player on the step, not only the one the merchant spoke to; the port takes them from the merchant and his player only. 196's Court Magician gave another staff on every press; the port gives one at a time.
- [x] F204 Q10452, Q10531, Q10532, Q10799, Q10800: wrong lists and open buttons. 10531's kill list has the level-50 Headless Knight (20146) where Dragon Valley's (23440) belongs, and 10532's has the northern Emerald Dragon (23426) where its comment names the Vampiric Drake (23433); the port counts the valley's monsters. 10799's start showed no page; the port shows it. 10799's and 10800's `giveReward_<id>` paid 30 of any item id a hand-made bypass named; the port pays only the six stones Namo offers. 10452's reward button paid at any step, from the moment the quest began, and a kill whose item was already held fell through Java's switch to the next kind's, so a Fantasy Mushroom gave a Sticky Mushroom's spore; the port pays at the last step and each kind gives its own item.
- [x] F205 Q00019, Q00237, Q00238, Q00239: open reward buttons and a stranding talk. 19's Tunatun button paid whoever held the quest's veal, started or not; 237's Helvetica and Athenia buttons paid at any step, and again after the quest was done. The port pays only a player on the quest, and at 237 only the one carrying that NPC's letter (cond 5 or 6). 238's and 239's talks took the ten pieces before the button that moves the quest on, so a player who closed that page was stuck at cond 2 for good; the port takes them at the button.
- [x] F206 Q00278, Q00452, Q00457, Q00464, Q10418: rewards for nothing, and a quest nobody could start. 278's and 10418's reward buttons paid at any step, 10418's again after the quest was done; the port pays for the 300 manes and the dead Zaken. 452's corpse with no tag still finished the search and Jakan paid; the port sends the player to another corpse. 464's book paid at any of the eight friends; the port pays at the one Sophia named. 457's Gumiel appeared only when `isNowAvailable` held, which is false until the quest has been finished once, so nobody could take it a first time; his three lines went through `Npc.sendPacket`, which does nothing; and a logout left the quest running with no escort. The port shows him to anyone who may take the quest, broadcasts the lines, and ends the day's escort at the next login.
- [x] F210 Q10293–Q10296, the Library of Sages and the Monastery of Silence. Dead clicks: the instance scripts took over the first talk of Sophia, Elcadia, the piles of books, Eris and the teleport devices and said nothing, so nobody could change rooms or leave. Open buttons: 10293's reward paid at any cond, 10294's right books opened from anywhere and over and over, 10295's barriers fell without their relics and its trap could be sprung again and again, and 10296's way out worked with Etis alive. 10294: Elcadia's blessing fell on herself, the reward button ignored the subclass rule, and the Odd Globe would not take back a player at cond 3. 10295: Solina's page set the quest back to cond 2, Eris never offered the way past dead guardians, a beaten tomb still said it was full, and a new monastery did not fit what was done in the old one (with all four relics in hand the walls stayed shut), so the tomb now starts over with it. 10296: the quest went back to cond 2 with each fight, and a player who left after Etis fell never saw Elcadia again. 10295 and 10296: a refused player was shown nothing. The library had one Elcadia more each time the player came back.
- [x] F211 Factions and Q00665–Q00673. Factions: the window's progress bar ran from the end of the last level to the end of the *next* one, so it fell back long before it was full; it now covers the level the player is in. 665: the amity test was the wrong way round (the two-boss mission went to new members and was refused to members of level 4), its refusal button answered nothing, two buttons on its confirmation page lacked `Script`, the mission could be chosen again at any step, and a party's kill could fall to a member with nothing to hunt. 666 and 668–673: the reward button paid at any cond. 666, 668 and 669: the next day's first click said "no quest". 667: a player under 85 was shown nothing, and its Anakim and Lilith (25915, 25919) are spawned by nothing, so the grand bosses (25286, 25283) count too. 672 went by 673's id.
- [x] F212 Penny's missions (Q00561–Q00563) and their dailies (Q00580–Q00584). The missions took yesterday's dailies for today's, as a daily stays "completed" until it is next talked about; 561 paid at any step but the first two. 561 and 562: the buttons and NPCs of the way worked at any step and could set the quest back, and Penny's reminder at cond 2 was a page that does not exist. 562: Lapathia's page gave a scroll of escape with every click, and using hers took all the player had. 580: its way into the ruins was open to anyone who had talked to Hadel once. 581–584: "I'll check the Adventure Guild's mission" answered nothing. 580–584: the reward page thanked at any step, and a party's kill could fall to a member who had finished.
- [x] F213 Q00565, Q00566, Q00571–Q00574, Q00576, Q00585, Q00586, Q00774. 565 and 566 have 562's faults (F212), and its pages: they send the player to the Altar of Evil by a gatekeeper who is not in the quest, so the Fairy Citizen and Nerupa now take a player who has skipped the rest of the way. 571–576, 585, 586 and 774: the reward button paid at any step. 571 and 572 showed a player with more amity than they were written for the refusal, and started all the same; they now show the mission. 574's first click on the next day said "no quest".
- [x] F214 `KartiasLabyrinth` cannot be finished: its monsters spawn untargetable and invulnerable, and wake when they see somebody only with a script value that nothing sets. Also: timers without an instance in their key, so two labyrinths at once cancelled each other's; `MONITOR_WAVE` outlived room 1 and opened room 2 by itself; the Life Plunderer stayed after "has disappeared", and one blow could kill it with no step at all; the party's last wave of room 1 did not move, and its fifth stage of room 3 spawned the fourth's monsters again; a room 1 or 2 Watchman could reopen the third door; `TELEPORT_2/3_ENABLED` were set and never read, so who was late for a door stayed behind it. Q00494–Q00499: no credit when a helper struck the last blow; the reward was refused above the level range, though the page speaks of a level too low. Q00564, Q00570: yesterday's dailies counted; the reward was paid without the Researcher; the talk's buttons set the quest back at any step; Penny's reminder was the reward's page; the first click on the next day said "no quest".
- [x] F215 Q00567–Q00569, Q00588, Q00752, Q00753, Q10387. 588, 752 and 753 paid at any step, and 569 without its daily; 753 finished again at every kill after the last. 567 and 568: the button that takes the mission led nowhere, Hesed gave a scroll of escape with every click, and Penny had nothing to say at conds 3 to 5. 567–569: yesterday's dailies counted, the buttons of the way set the quest back at any step, and the NPC who sends the player on said nothing. The first click on the next day said "no quest" (588), or a guide offered Penny's mission (567–569). 10387's third reward is four pouches on the page and was one in the hand. And `UseItem` refuses a quest item with an action unless it is `is_questusable`, which no item is: Verna's Vaccine (753) could not be used, nor can 89 others in later quests (the Pailakas', 901, 905). The port lets those through that are there to cast their skill (`ItemSkills`, `SKILL_REDUCE`).
- [x] F216 Q00466, Q10301–Q10307, Q10310, Q10312 and quest-starting items. A double click on an item whose action is `START_QUEST` did nothing unless it has a page to show: 17747 (10303), 34033 (10304, refused as a quest item too) and 35702 (756) could not start their quests; now it starts them. 10301, 10302, 10305 and 10310: `giveReward_<item>` gave whatever item the client named; only the page's six stones now. 466, 10304, 10307 and 10312 paid at any step, and several buttons set the quest back (10301's gave ten more crystals each time). 10304: Ron's death did not end it, and every kill after Mukshu's and Hornafi's set it back to step 7. 10305's count could be sent by the client. 10306's reward page and 10307's page after Kimerian were named wrong; 10307's "Jesophina's Companion said..." led to its own page, so it could not go on, and "Are you ready to go?" did nothing (it now asks for `KimerianCommon`, when that is ported). 10310 counted the Garden Destroyers twice and the Outdoor Gardeners never. 466: Noeti offered Asterios' quest, and neither said anything at some steps.
- [x] F217 Q00465, Q00468, Q00469, Q00749, Q10315–Q10318. 749 could not be taken or finished: its maximum level was given as a minimum of 100, the page of the missions was named after another quest, the event 773 sends it had another name, 774 sent none though the pages ask for either, the intermediate mission's button had the wrong number, and the points went to the Giant Trackers. 465, 469, 10315, 10316 and 10317 paid at any step, and Spezion's death set 10316 back to step 2. 10318 gave the killer the residue of a party member's quest. 468 named a page for the low level that is not there; the port shows the plain refusal.
- [x] F218 Apherus and KimerianCommon. Apherus: that the gates were open was never noted, so whoever went in was sent to town and each click took another key; the package's button deleted whatever NPC the player last spoke to. Kimerian: the deaths of his five ghosts ended the ghost's illusion, not his; ghosts killed within six seconds would have left him invincible; the third trap's watcher (33396) was not listened to; Noeti's last page was named with a space before it, and its button lacked the word `Script`.
- [x] F219 PrisonOfDarkness. Spezion's death ended nothing: the instance ran out its time and set no re-entry time, Josephina's page with the way out never showed, and its button would have left the player in the instance. A time bomb called its guards again at every click; a second first bomb was put 1000 under the floor; whoever left the garden without a record held all the others in it; Josephina could be asked for Spezion twice. And a watcher (`addCreatureSeeId`) never forgot whom it had seen, in the port only: the portal would have sent each player on once. One who teleports or leaves the block is forgotten now, as in Java, and one still teleporting is not seen.
- [x] F220 NornilsGarden. It could not be finished: the checks that open the second and third doors run every 15 and 10 seconds on a destroyed generator, whose timers stop when its remains go after 7; the port hangs them on Spicula Zero. The first generator could be destroyed from afar before it had seen anybody; now nobody can target it until its first clones are dead.
- [x] F221 Fortuna and Q10304. The quest could not be finished: it waits for a Konyar (25845) other than the one in Fortuna (25843), and Mukshu (25838) is announced with Hornafi but no template or script spawns him. The quest takes any of Konyar's three shapes now, and the script brings Mukshu. A player who left and came back through the button that enters set a second count of the waves going, which called some twice.
- [x] F222 Q00751, Q10377, Q10378, Q10380 and the GuillotineFortress AI. 751, 10378 and 10380 paid at any step, and 10377's buttons set it back. The tombstones of 10377 showed nothing when clicked, quest or not. 751 gave the flesh of a party member's quest to whoever struck the last blow. 10379's and 10380's counts were always sent as none. Two lines with a name in them were sent without it. And "Chaos Shield breakthrough" came again at every blow after the shield broke, to everyone around each party member.
- [x] F223 Q10560–Q10565. The buttons of all six worked at any step, the rewards among them, and those of 10560 and 10563–10565 without the amity asked for. In 10561 Penny gave 200 amity points at every word; they now come once to each character. 10560 had no page at four steps, so a window closed at the wrong moment left nothing but to abort it, and no buff for a Sword Muse or a Spectral Dancer (they get the Warrior's). 10562 was open without 10561. 10561 and 10562 named a refusal page in the wrong case. 10565 told who had not done 10564 that the quest was over.
- [x] F224 Q10566, Q10575–Q10579. 10566, 10576–10579 paid at any step, and the buttons that hand out practice gear did so as often as pressed. 10566 hid two of its pages, had none for a window closed on the last one, and whoever gave it up lost certificates that cannot be earned twice: it now counts the missions done. 10575–10577 sent a closed window at the first step nowhere, and 10575 never gave the bait then. One button of 10579 did nothing, and its three stones could all fail (one time in eight) with no way on: Ferris gives three more.
- [x] F225 Q10567, Q10571, Q10594. 10567 is 567 and 568 over again: paid at any step, the button that takes the mission led nowhere, the buttons of the way set the quest back, Hesed gave a scroll of escape with every click, and Tapoy, Hesed and Penny were silent at some steps. 10594 asks for any 200 monsters in the Seed of Hellfire, but the two plain Kundas (23235, 23236) did not count. 10571: the reward button of a player fallen below 95 did nothing; it now says why.
- [x] F226 Q10381–Q10384 and the Temple of Tauti. 10381 could not go on: Kbaldir's and Sizrak's first buttons did nothing; two of its pages were never shown. 10382–10384 paid at any step. 10382 told one player of the whole channel of Tauti's death, and 10384 gave the killer alone a fragment; now everyone of the channel in range. 10383: the Zofan of the southern district, where Fergason sends the player, had no petra. The temple: the revolutionaries, whom Finaria asks to help, had to be killed too; the device's buttons set the fight back at any stage, and in the common temple each click of "Go upstairs" moved everyone and called one more Tauti; the axe did not come if whoever struck the blow had left. The marks needed to enter were not asked for, the level pages were swapped, and Tauti had no skills.
- [x] F227 Q00754–Q00756, Q10705. The dailies 754 and 755 could be done once and never again. 755: Aku's minions did not take the Petras though he says they do, and the Petras beyond the fifty, which 782 pays in, were taken too, as they were on giving up. 756: Aku's button paid without the Petra, and a second one on the same day said "no quest". 10705: the page that takes the quest never showed.
- [x] F228 OctavisWarzone, Q10351, Q10354, Q10704. The timers between the stages hung on whoever struck the last blow, and stopped with them if they left. Those between the two doors when these closed were shut in. Gladiators still to come, or waiting to respawn, when the second Octavis fell joined the last stage. The quests counted only the killer's party, though the arena takes a command channel of two or more. 10704: the page that takes the quest never showed, and 10354 paid everything again after it, though the page says the bottle alone.
- [x] F229 IstinaCavern, Q00149, Q00150, Q10703. The ballista's charge overflowed above 21.4 million points (71% of the common one, 7% of the extreme one), an uncharged one still hit once in a hundred, and an Istina it had missed died and paid all the same, though Rumiese says she got away. If whoever had done the most damage had left, nobody could kill her. Her reflection was announced but lost when it fell due during another cast, as the first one did, or while she walked. The quests counted only the killer's party, though the cavern takes a command channel, and 149's reward buttons answered as if they had paid when they had not. 10703: the page that takes the quest never showed.
- [x] F230 TeredorWarzone, Q00459, Q00460. A blow that took Teredor past a whole stage of his HP ended his walks for good; every blow of a beetle hatched the eggs around it, not only its incubation; a dead egg could still hatch. 459 could be taken again on the same day after one look at its "once a day" page, and the next day's first question said "no quest"; someone who had it was shown the page that offers it. 460: Filaur's button paid at any step, without the fragments, and a fragment for a party member's quest went to whoever broke the egg.
- [x] F231 Trasken, Daichir, Q00759. The fight could not be finished: nobody was ever taken to the heart, and whoever got there was moved out at once (the two places were swapped); a Trasken killed by plain blows left the fight on for ever. Everyone who came in brought all his monsters again and set the fight back to its start. Kills were counted over the server's whole run, so a second fight stuck at the tentacles. The end of a fight deleted the cave's own people too, with the device that leads out. A raid that left kept the cave shut until a restart. The heart took one player, whatever the raid's size. The stomach glands never came back, and a raid above 102 counted as a small one. 759 waited for the death of Istina (29195), not Trasken's, its paying page never showed, and those who had just destroyed the heart could be left out.
- [x] F232 Beleth, Wormhole, Q10455, Q10459, `SpecialCamera`. No blow was ever noted, so the fight was called off a quarter of an hour after it began, struck or not; a fight called off left the way in shut until a restart, and its pending scenes and likenesses came into the next one. Beleth's statuses were a row of their own, so the administrator's page showed him dead as fighting. Whoever left during a scene stayed spellbound, and an administrator lost their own invulnerability in it. The priestess answered with the coffin's page and gave its ring. Too many at the Wormhole were told that they were too few. 10459 could not be finished: the Leona who pays (33899) stands nowhere, so the one in the camp (31595) pays too; and only the killer's party counted. 10455: Devianne's button set the quest on at any time. The shorter `SpecialCamera` constructor handed its numbers on one place off: turns were lost, rises went out as turns and the wide-screen mark as a rise, in Beleth's scenes and in all 38 of Frintezza's shots.
- [x] F233 Anakim, Lilith, Q00667. The floor of both chambers (-5520) lies below their zones (from -5500), so whoever struck the boss on foot counted as outside and fell dead, and nobody in there was sent out at the end. The way to the chamber left from a fight called off let the next raid past the remnants. A boss killed shortly before his day came back while the old raid was still inside, whose end then threw out the new one. Too many players were told that they were too few. 667 counted only the killer's party, though the two take 98 players at the least.
- [x] F234 CavernOfThePirateCaptain. The difficult Zaken never spoke when he showed himself: the script compared the instance's template (135) with his own id. Two blue candles lit within half a second of one another, as the last two, called his crew twice.
- [x] F235 Stage1 (Tiat), EnergySeeds, `GraciaSeedsManager`, Q00777, Q00779. The four traps that call the garrison never went off, having no skill to reach anyone with, and ownerless traps answered to monsters as well, among whom they lie. A spawn device went on sending monsters after it was destroyed, until its wreck was gone, and those it sent turned back when they had come to the door. Every one of Tiat's deaths opened the seed's doors, not only the tenth; a state set by an administrator opened and closed nothing; energy seeds still due when the half day ended came twice in the next; and what burst from a seed left after 30 seconds even in a fight. 777 counted only the killer's party, though Tiat takes a command channel. 779's reward button ended the quest for the day, unpaid, at any step.
- [x] F236 BaylorWarzone, Q00180. Only the party's leader could ask to be let back in, and whoever came back stood behind the door that had shut; each may return alone now and is brought to the fight like the rest. The prison guards all saluted at one time, for their delays were asked for in the wrong order. The entrance lost its last shots: the eye they are seen from was removed before them. 180: a Baylor killed after the quest was done gave another mark and set it going again, and each of the two Baylors gave a mark.
- [x] F237 The last 177 quests, in one block. The same few faults again and again, each noted at its quest: a button that pays or moves the quest at any step, without its items; a kill counted for the killer's party only, or several times for one member; a step that is never set. **Quests nobody could take or finish in Java:** 10539, 10873 and 10882 (the buttons of their pages name another quest, or a page that does not exist), 10568, 10569, 10598 and 10599 (they ask for faction level 7 or 10, where those two factions end at 6), 10825 (its captain is not the one its script answers for, and it never hears of a siege's end), 10836 (the seal is never given), 10845 (the captives have neither page nor button), 10853 (its kills are written under another monster's number), 10854 (one player's reports were everyone's), 10875 (its certificates do not exist; the factions' levels count instead), 10882 (its pages are an item that does not exist) and 10883. 10827 made its taker Exalted, 10826 gave out free knives, 10876 took every gemstone of the player's, 10814 took the same hat twice.
- [x] F238 BalokWarzone. Balok, his wardens and the one on its way were one set for every party inside, so two fights at once drew on each other. At half his health nothing hurts him until his eight wardens are dead, but every blow put their coming off by two seconds, and a warden's death called the next through a timer nobody answered: a raid that kept striking saw none of them. A warden not killed at once was replaced by another, and its death then counted for nothing, so he stayed unhurt for good. Whoever he meant to lock up was taken even if the spell was never cast, and from wherever they had gone. No day of return was ever set, so he could be fought again at once. The prison keys of an earlier visit were taken from whoever asked, let in or not, and from no one else in the party.
- [x] F239 Lindvior, LindviorBoss, Vortex, KatoSicanus. Everything meant for 75, 60, 40, 35 and 20% of his health stood behind a test for "80% or less" that always came first, so the great whirlwind and the small ones never came. He changed his form only between two marks: a raid that brought him down faster killed him on the ground, and that counted for nothing: no drop, no quest, no day of return. Each form began his brood anew and left the last one coming, and his death ended one of the five. Any monster that came into the place called off the end of a fight that was lost or left. The calls to protect the generators were begun once for each player and never ended. The body slam and the tail swipe could not be reached; the binding as he takes off had no target. The flight over the place was shown from an NPC already gone, with its values one place off (F232). One whirlwind's end stopped all the others, they threw people in a few directions only, and the great one healed whoever had less left than it leaves. A second raid was let in while the first was at the generators. The page for a raid too far away showed `%min%`.
- [x] F240 Helios, Kekropus. What a fight had behind it was never forgotten, so the next one had no announcement, no rage, no spears, no cannon, no Origins and no shield until the server was started anew. The five hours a raid has hung on his first form and ended with it, so a raid beaten by the second or third kept the throne shut for good. Leopold fired twice as often at the third form as at the second, the first of the two fires never to end, and went on after it was destroyed. A spear was still announced once its watchman had fallen. The spears and the cannon chose the dead too, and wandered off, silent while they did. A form that did not die by a player's hand was followed by nothing.
- [x] F241 Ramona. She changed only between two marks: a raid that brought her down faster killed the first form, and nothing followed, with no drop, no quest and no day of return. One blow of each form came by itself and no more; the rest were chosen for every form from the last one's, among them Napalm Death, which is no skill of hers, in place of Hyper Mega Telekinesis, which is. Every creature in the room counted as one of the raid, the Controller too, and one that came into its sight after it could be broken made it unbreakable again. The zones through which the generators strengthen her lie 8,000 away from her room, and knew only players. A form that was not beaten within twenty minutes left, and the raid waited a quarter of an hour more before the empty room. Her escort had nobody to go for.
- [x] F242 Kelbim. Three of the four spells that shake the place were each one number off in the list, so his Ultimate Protection was cast on the raid's side in place of the Tornado Shackle, and Storm Rage in place of the Flame Thrower. How many guards come was drawn anew for each of them, so there were hardly ever the many that are meant. Members too far from the device were answered with a page whose number was missing. After a server start the doors on the way to him stayed shut while he was there. A death that was not by a player's hand was followed by nothing.
- [x] F243 Anais. His furnaces were lit once in a server's run, so a second Anais had none. A ward that ended put out whichever furnace was lit last, not its own, and all wards turned to whomever the last of them was sent after. It died in the same moment as it began its last burst, which therefore never came. If he was after a summon, the ward stopped before it began.
- [x] F244 Queen Shyeed. The blessing she leaves was gone after a server restart, with her still dead (a second server variable, `QueenShyeedKilled`, keeps it). A death that was not by a player's hand was followed by nothing: no return, no blessing.
- [x] F245 The Pailakas. Lematan never boarded his ship: Java compared places by reference, and he stood at the gangway with his mind off. A powder keg that killed one of quest 129's three took its scroll or step with it; a player who strayed into the sea after Lematan was gone was not fetched; everyone's tigress in sight went when one player left Devil's Isle. Entry to 43 and 44 asked for no quest. 144's second step came even when entry was refused; Latana and the wizards acted on the player they saw first and stopped when that one left; a cleared room with nobody inside never opened; cameras, target and flames were never removed; a wizard hated whom it had healed. Under the castles the waves hung on the party's leader and stopped without them, a wave that came early counted as one won, and the castle's day was forgotten with every restart.
- [x] F246 The past and the Nursery. **Sanctum of Dawn:** no guard ever noticed anybody (Java waits for an aggression none of them has), and nothing called the six priests of the ritual; the Light of Dawn confirmed those the instance refused. **Necropolis:** Anakim and Lilith spoke each other's lines; their fight ran on whoever opened the gate, anew with every press, and stopped when that player left; the gatekeeper opened and then said there was no quest. **Talking Island Past:** whoever passed the temple's watchers on the way to Biotin met no knight on the way back, and each return brought another. **10385:** the five places had no quest button, so they said nothing and a player who left the past had no way back; a lost messenger of Shilen could not be called again. **10472:** the marketeer drained the player at any step; an event no page has took anyone to Talking Island. **Nursery:** a Maguen with one stolen piece could not be caught; residue in the bag of a player who was away at the end was not counted; the counter stayed on the screen.
- [x] F247 The chambers for a party. **Chambers of Delusion:** no button of any page worked, for each names its own chamber's script (`ChamberOfDelusionEast` …) and Java has one `ChamberOfDelusion`; behind them "another room" and "outside" refused whoever was in a party and led it, and failed for the rest; the chest that went wrong blew up the others and not itself; each death of Aenkinel put four more chests on those left from the last. **Dark Cloud Mansion:** a false sample that was struck stayed when the seven were taken away. **Nightmare Kamaloka:** a member who had left could not come back without the leader.
- [x] F248 The Crystal Caverns and the Altar of Shilen. **The portal:** its lights never changed for those standing by it. **Emerald Square:** a Stronghold Fragment (17606) never set off a cannon (an item used on the spot tells no NPC of its skill, and the script waited for a blow), and the cannon's death that follows, having no killer, opened nothing; a plain Veridan did not shut the gate behind the party. **Steam Corridor:** the sixth portal was open from the start, and the last room opened the fifth again. **Coral Garden:** a golem left behind once could not be left behind again. **Altar of Shilen:** the players, kills, offerings and altars of one copy were those of every copy; the offerings never went out; an altar took nobody further once the next door was open, and then scattered them by the template's id; each hidden spot brought six Etina for each player every two seconds for good; Maliss rose again once for each player. **All targetable/untargetable NPCs:** the client has the state from `NpcInfo`, which a change did not send.
- [x] F249 The Ashen Shadow Revolutionaries and the Command Post. **Command Post:** it could not be finished: the cells opened by how many NPCs the instance had left, counting those of the first floor that need not die and the five freed vanguards. The gates between the floors counted who had gone up, so one who left or came twice shut the rest out, and whoever came late stayed below. The watch stood with the one who entered first and fell with them. The vanguard, freed, appeared on Burnstein's floor and was told to walk to a place under it; now where they fell. Each step of a cell's inmates put the nearest player at the head of their hate again. **Both:** a member who had left could not come back without the leader.
- [x] F250 The Dimensional Warp, Makkum in the Dimension and the Tainted Dimension. **Dimensional Warp:** Einster sent nobody to the upper floors, since nothing in Java sets what he asks for; his page names quests 10801–10805, and those are asked of everyone inside. An imp came once in a hundred deaths whether 12, 240 or 1,200 crystals were paid (a whole number under a hundred against 0.3, 0.6 or 0.9): here 0.3, 0.6 or 0.9 in a hundred. The dearest price pressed without the crystals counted all the same, and a second press within the second paid twice. The crystals were shared by the size of the party, so one inside for an absent party of four paid a quarter; here by who is inside. Whoever was short was not named. The clock ran on one player, and the floors stopped when that one left. Going up left the lower floor's timers running; asking for a floor already passed emptied the one being fought on, which then could not be cleared. After the abyss was reached directly, the Einster below said nothing was paid. Each cleared floor lost up to 59 seconds of its three minutes. All traps reached as far as the last one set, and each skill caught one player of those near. **Makkum:** the bypass let in anyone of level 100, without the quest. **Tainted Dimension:** the dead who rise were to cry out 15 to 18 seconds after coming, and the scene ends after six; here after one to four.
- [x] F251 Messiah Castle's outer fort and the castle dungeons. **Outer fort:** the commanders yet to come were one set for every channel inside, filled anew by each channel that entered. A commander's death opened the Sayune of the zone the killer had entered last, in that fort or an earlier one, for every channel and for good; here the stronghold's own, in that fort alone. It also sent away the helpers of the other commanders still fighting. Varonia and Aronia had one call for help between them; Cornix said his line once for each of the eight he calls, and Caranix never. The siege tanks and magic cannons have a part that strikes back, but were never told of a blow. A channel with one member under 100 was let in up to that member. **Castle dungeons:** each castle's day was forgotten with every restart.
- [x] F252 Memory of Disaster and the Mystic Tavern. **Memory of Disaster:** the pullers, the soldiers of the reinforcement and the Teredor that chases Wirphy were told their part only after they had come, when the script had already asked for it. That Teredor falls at the eightieth blow, but the blows were not kept. The dwarves' charge hung on Bronk, whose corpse is gone first. Trasken and the cannons began each spell inside the one before. Whoever left early was still drawn into the world's own Dwarven Village. **Mystic Tavern:** the whole party went in from wherever its members had got to, dead or in another instance, and an employee already walking could be sent for by a second party. **Freya:** quest 835 moved a step at every press on Sayan's last page, so the labyrinth could be skipped or the end missed; the way back took the leader alone; the door opened with somebody missing; the Ice Knight had nobody to fight. **Tauti:** two doubles came whatever the party, and each took every player; the end hung on a Deton already sent away, so the story never ended; the first archangel could play the last one's part.
- [x] F253 the Balthus Knights. Their companions are folk, whose AI knows no attack, so they never struck Antharas, and the gem dragons hated Stig without ever going for him. The bombers' timers had no player and their orders broke off the script, so none came or blew up. Whoever killed the dragon's other shape without its breath was left standing there. The knights' weapons (48194–48201) were kept when the nest was left, and 10555 gave one at any step. The yoke of the cage's gem dragons has no effects in the datapack and never held. Tarti judged the equipment by the last slot alone, never used one of the lines, and set the phase back for anybody. With `BalthusKnightsEnabled = 1` the premium account was checked on the selection screen only, and any people could take any Balthus class.
- [x] F254 the people of Talking Island and the Harnak Underground Ruins. Heymond's lines were said by Banette. Rinne took the parasol out, and put it away, every 83 minutes instead of every few seconds. The guards of the Ruins of Ye Sagira were set on a monster by a blow of its own that they are proof against. Harnak's demonic monsters never came: the script looks for spawn groups by the name of the zone, and neither those names nor any demonic group is in the datapack. The zones of its third floor lie 32 700 units off the rooms, so nothing was counted there. Kills during the ten minutes took their clock off the screen, and a corpse could still call for help.
- [x] F255 Dragon Valley and the small areas. The Dragon Vortex never began the minute's rest it asks about. The leopard dragons were told to attack without hating anybody, and stood still. A Fury Kiku came to every member of the party, wherever in the world that was. Namo, Rakun and the Mercenary Captain went on calling every three seconds for good. Masa took no notice of those first seen from afar. The traps of the Garden of Genesis were gone before their spell was cast. The button on Eubina's page is Rotoeh's, and showed Rotoeh's refusal.
- [x] F273 `TransformLevelData.getStats(stat, default)` answers the plain default for every stat its row lacks, so at any level with a `<levels>` row (69 of the 111 reachable transforms) the template's `<base>` and `<moving>` values are lost and the form fights and moves with the class's. The port keeps the template's value where the row has none.
- [x] F274 The 28 "+N … Pack" skills (27318…) nest their item in `<items>`, which Java's parser keeps as a sub-set; `Restoration` reads `itemId` 0, says "There was nothing found inside" and gives nothing. The port reads the nested item, so the pack gives it at its enchant level.
- [x] F275 `MpRewardTask.run` stops on `--_count <= 0` before it adds anything, so a ten-tick reward pays nine tenths, and a `DIFF` reward divides two ints (`53 / 10` is 5 a tick, 45 in all). The port pays the whole `value` over all its ticks.
- [x] F276 `Player.updateActiveBroochJewel` walks `BroochJewel.values()` down to index 1 (`i > 0`), so the first entry, Ruby Lv. 1, is never the active jewel while Ruby Lv. 2, with the same animation, is. The port looks at all of them.
- [x] F278 `ValidatePosition.runImpl` lets a flying or swimming player take the client's z with `setXYZ(realX, realY, _z)` but leaves its local `realZ` at the old height, and the out-of-sync snap later on picks `realZ > _z ? GeoEngine.getHeight(_x, _y, realZ) : _z`; so a wyvern rider or swimmer who went down and is more than a second of movement out of step lands on the geodata ground, the terrain under the wyvern or the sea floor. The port compares against the z it has just taken from the client, so the player stays at the client's height.
- [x] F272 `announces-show.htm`'s Restart button reads `%id` without its closing `%`, so it was never filled in and every press answered with the syntax of `show`. The page is filled in with the id there too.
- [x] F271 the Sel Mahum cooks. An attacked cook was to feed the attacker Salmon Porridge for as long as the fight lasted, harden after a minute and fight back after three; Java fed only while the three minutes had *not* begun, which they had from the first blow, so the cook did none of it and gave up at once.
- [x] F270 Beleth's coffin. A restart before the raid leader took the ring lost the coffin and its heir, and the ring with them. The heir is kept in the global variables (`BelethRingHeir`) and the coffin comes back at the next start.
- [x] F269 walking with the keyboard. The mark of a keyboard walk outlived it: a later chase or walk took no paths through the geodata either, until a stop. Here it ends with the walk, and no chase carries it. Java's `stopMove` to the last server position also turned the player to heading 0; here they keep their own.
- [x] F268 a walker stopped on the way. A player who had clicked more than 3,000 units off and ran into a wall, or who ran into one on the way to an attack, was halted but kept the walk, so they counted as moving until the next order; the first of the two was never shown to anybody.
- [x] F267 the fences. A closed one barred every line that passed near a corner, for a side was taken as endless. Those stacked on top were never taken off the client's screen when a player walked away. The GM's list had no link to its last page, so the eleventh fence could not be reached; one without a name was called "null"; `//gofence` went to any object.
- [x] F266 the lifts of Magmeld and Cruma Tower. A player could step off at any point in the world the client named. Whoever teleported away from inside one could never get on it again. Who logged out inside came back in the middle of the shaft. Others saw a newcomer in the middle of the lift, and a lift that came into view on its way stood still.
- [x] F265 the Ceremony of Chaos. Nothing ever opened its registration; with too few registered it stayed open. One arena took everybody, and one arena's limit was the limit of all. Who gave up was dropped inside the arena and never sent out; at the end of its time the arena closed on them. A servitor's kills did not count. Whoever had killed most won, the fallen included, not the last one standing; the second best killer was paid, 123 Marks of Battle instead of the configured reward. Everyone was told they had won. The month's marks counted the Mysterious Box. The arena's exit has two coordinates swapped.
- [x] F264 the Underground Coliseum. The first team was blue in every message and red in the arena. The party that stayed on kept its victory and its kills, and so won the next match however that ended. A team was never found wiped out, for the last to fall still counted as standing, and one whose tower fell when all lay dead lay there till the end. Who fell to anything but a player never got up. The fourth room was never used. The best team was overwritten by any later one, and its second record never reached the database. The registered stayed on the list over the closing, and a countdown went on through it. Only the leader was looked at for another event or a cursed weapon. Who logged out came back inside the arena.
- [x] F263 Krateis' Cube. Whoever had fought once could register for no event until they logged in again, and the fallen were sent off dead. Who registered during a match was put into it, and lost their registration when it ended. Those at the manager when too few had come stayed on the list but never counted again. The limit of 25 was never looked at. The doors went on turning for ever after the first match. A respawn begun in the last seconds pulled the player back into the waiting room. A pet or servitor never got the buffs. Who logged out stayed on the list. The manager always spoke of 27 or 57 minutes.
- [x] F262 the seasonal events. **The frame:** what drops was settled by the hour the event began, so a drop period of its own was ignored, and whichever event ended last put out the shrines of all. **The scripts:** the Heavy Medal game threw at the last badge, and paid at 51 in 100. Noelle's three blessings paid their marks when the player had been refused them, and a party's only to its leader. The Lovers' Jubilee opened a page that does not exist and gave its necklaces for nothing. Freya and Yogi refused whoever had exactly the price, and Yogi sold again in the last minute of the wait. Rudolph's `reward` answered with text. Jack Sage's blessings broke off. Alegria was counted as here after she had left. **Saving Santa:** begun late it never took the players in; the winner was paid twice, the win lines were one off, the ticket page was shown the wrong way round, and the hat took 50,000 Adena without a word. **The birthday:** each was found by two resets and its gift mailed twice.
- [x] F261 alchemy and the Monster Book. A recipe above the level known was converted all the same, and one stack in two places of the cube counted twice. A card with no reward left, and a card that does not exist, threw.
- [x] F260 the fortresses. **Siege:** the clan beyond the limit of attackers was told it had registered. A withdrawn clan's camp stood on. The suspicious merchant, gone for the last ten minutes before a battle, stayed away when it was called off. A mounted leader picked the combat flag up and could not hold it, so it sat in the bag; whoever carried it could take it out of their hands. With more than an hour to go two countdowns ran at once. **Owner:** a fortress lost kept its contract in memory. A second change of hands brought the envoys twice; an envoy who had been answered was back every minute, and took the answer from anybody. **What is rented:** HP and MP recovery looked the fortress up by the clan's castle and never worked, and divided the level by 100 as an integer, which at a castle stopped the MP recovery it was paid for. A fortress' teleport buttons did nothing, a lack of adena was answered twice, an unknown level cost as much as the dearest one, and an old period's timer took a newer function away. **Dungeons:** the day of a visit was forgotten at a restart, and quests 511 and 726 could be begun without the fortress.
- [x] F259 the Olympiad. **Results:** after a crash the result was raised twice more without a winner, so the winner's bout counted twice and their run of wins ended; a tie raised none at all. (Here a tie counts for the daily mission and quest 551, not for Q10813 and Q10819, and breaks the run of 553.) After a default the result window was never sent. **Bouts:** after a default, the fighter who had been ready was stripped, made invulnerable where they stood and counted back to a town they had never left. `RealDamage` left a fighter at 0 HP without ending the bout. A fighter or spectator who logged out was left at the arena's coordinates. The first spectator in a stadium kept the others from the combat zone's notice, and the first who had left kept the rest from the new pair's bars. **The evening:** on a night without bouts the waiting lists were never cleared, and a window that closed after the round had ended stayed open. **NPCs:** the Monument gave its weapons to anybody who sent the bypass, the buffer answered any bypass, and a hero's page left out every fight of the current month.
- [x] F258 the Limit Barrier of the raid bosses: after exactly six hundred blows it stayed for good, and each blow while it was being put up broke it off and began it anew. **Since removed (2026-12-23, user decision):** Java's `LimitBarrier` is `@Disabled` ("does not go well with low population servers"), so no raid boss puts up the barrier; the script is unregistered here too. Do not port it back.
- [x] F257 the Seed of Annihilation, the Megaliths, the Atelia Fortress, Fantasy Isle, Venom and the last small areas. Whoever had left a Maguen of Nemo's before its trial was over could never have another; plasmas of two colours never mixed, and their power was refused since the Maguen was still casting; it also wandered off and then could not cast. Until somebody came to Hellbound the monsters of two stages of the Megaliths stood together. The evening on Fantasy Isle began at a time that depended on the server's start, and one of its lines was never said. Venom was never put into his prison, its gate opened two and a half hours before the siege, not a day, and only after a restart in that time. The third stronghold of the Atelia Fortress could not be taken, its raiders never spoke, and Geork's return undid what Burnstein's death had done. Theorn tried for any of the five rewards at once and paid those who had just lost. Lindvior's flight, after a start on a Saturday, came on Wednesday.
- [x] F256 the outposts, the camps and the wild areas. The gatekeepers of the Ketra Orcs and the Varka Silenos asked for teleport lists that go by other names, so nobody ever got one. A Sel Mahum cook set another cauldron on the last one at every visit; those who came to eat grew tired instead of full. The Stakato leader's feast healed whoever fought it, and a cocoon went to every member of the party, wherever they were. Of a lizardman's gifts only the first was given. The spiculas were told to attack the golems without hating them. The experience for a quartermaster of the Cemetery was drawn between fifteen million and two. Kaysen, once freed and left standing, never called again, and answered through the bars.
- [x] F209 Q454, Q198, Q10292 and their instances. Q454: a soldier promised to someone who then left was nobody else's until a restart, and companions kept a quest they could not finish; a party made because he asked for one was left behind; each member who agreed restarted his clock; the second prize of each list dropped in 1% of cases, not 11%. Q198 and Q10292: one player's fight made Franz or Elcadia busy in everyone's instance (Franz for good, if the hideout closed on it), and Franz went on healing without end. Q10292: Franz's button set the quest back to cond 2 at any time, and Wood's page for a finished player has another name. Elcadia's tent: the Gruff-looking Man answered no click, so nobody could get in; and a look at the next quest without taking it shut the tent.
- [x] F208 The fight with Freya and its quests. Q10286 could not be finished: Jinia's last page closed the hideout, so the button that makes cond 5 had no Jinia left to answer it (cond 5 now comes with the page; the same dead button in Q10285 and Q10287 works). `IceQueensCastleBattle`: opening the door and Kegor's last blow moved on only one player's quest, not everyone's; a Freya felled by Kegor or Jinia, or in one blow from above 20%, left the raid without an end; whoever left during Kegor's entrance stayed invulnerable; a blizzard was announced but lost when she was busy; she walked back to her throne when idle; one of two Glaciers broken together never returned; `killFreya` answered a forged bypass.
- [x] F207 Q10283–Q10285, Q10289 and their instances: dead ends on the way to Freya. Jinia's first hideout closes when the player leaves and let in only cond 1, which the first entry ends, so whoever left early was stuck for good (the port drops `cond` from `JiniaGuildHideout1.xml` and asks for the quest's step in the script); the second put 10285 back to cond 2 on every return and had no Sirra for a player who had already called her. In the Mithril Mine only a millipede the player killed counted, so one that fell to Kegor left the fight without an end; the port counts every death. In the Ice Queen's Castle Freya walked back to her spawn point before her line and lost the blizzard, and the way out with it, when she was casting; anyone of 82 could get in by a hand-made bypass. 10289: a party member given a Mark of Darkness could never earn the Splendor one, the Leather Boots button gave the Boots recipe, and the Ring, Earring and Necklace buttons gave Vesper helmets. 10283: Jinia's and Rafforty's buttons worked at any step, after the quest was done too; the sculpture stayed busy for three minutes after Jinia had gone; she vanished instead of walking off.
- [x] F153 `BeautyShopData` files every race's sexes into one shared map, so each race ends up with the last race's list for each sex: Human females get the Ertheia female list, Kamael females a list the file never gives them, and a race and sex with no list throws in every Beauty Shop packet. The port keeps each race's lists and refuses a race and sex without one.
- [x] F152 A furnace lit in Sumiel's game calls `doCast(Mirage)` with no target, and the `ENEMY` handler returns nothing for a null target, so Mirage (`TargetCancel`) never lands. The port puts it on the player who lit the furnace.
- [x] F151 Sumiel's `restart` leaves `currentPot` where the last miss left it, so a retry's pattern shows only from that pot on. The port shows it from the first.
- [x] F150 `Minigame.onEvent` returns the event name, and `showResult` sends a bare string as a chat line, so `teleport1`/`teleport2` tell the player "teleport1". The port sends nothing.
- [x] F149 Sumiel's pattern rolls `getRandom(8)` for each of nine pots, so the ninth furnace never shows. The port rolls all nine.
- [x] F148 Sumiel adds a skill-finish listener every time her pattern ends and removes `ON_CREATURE_SKILL_USE` listeners, a different event, so none is ever removed. After a retry each Torch Light counts once per listener, moving two pots or spending two attempts; hits in the 4 s after a win or the last miss still count; and the same player's later Torch Light, with the room cleared, throws on its null room. The port checks each cast once, only between the pattern's end and the try's end.
- [x] F147 Skill 22035 (cake 106's buff once F144 pairs it) has `affectObject` `NOT_FRIEND`. From an NPC caster `NotFriend` is `target.isAutoAttackable(npc)`, false for a player near a Folk cake, so the cake buffs nobody. The port's datapack says `FRIEND`, like the holiday tree's 2139.
- [x] F146 `NpcBufferAI` reschedules itself after the skill's `reuseDelay`, and the cakes' and the tree's buffs have none: the task runs again at 0 ms, a spin for as long as the NPC stands. The port retries after a second when there is no reuse.
- [x] F145 `NpcBufferAI` calls `npc.doCast(skill)` with no target set, and the `TARGET` handler returns nothing for a null target, so a buffer whose skill targets one creature (cake 139's 22250, the Protection Stones' Arcane Protection) never casts. The port aims those at the summoner, whose buff level the stones already scale from.
- [x] F144 `NpcBuffersData.xml` gives cake 106 the buff 22250 and cake 139 the buff 22035. Cake 106 comes from skill 22034 and cake 139 from 22249, each one id before its own buff. The port pairs 106 with 22035 and 139 with 22250.
- [x] F143 `CastleCourtMagician`'s `giveTalismanR_active` opens multisell 789 for levels 85–89, the R85 *passive* list its `giveTalismanR_passive` also opens. The active lists are 793–796, and 793 names the court magicians as its NPCs. The port opens 793.
- [x] F142 The Adventure Guildsman spends and pays PC points with `setPcCafePoints` alone, so the client's counter shows the old total until something else sends `ExPCCafePointInfo`. The port sends it with every change (`pc_cafe::set_points`).
- [x] F141 The Guildsman's lottery page says one ticket a day after 6:30 AM, but `USED_PC_LOTTERY_TICKET` is set for good and nothing clears it, so each character gets one ticket ever. The port clears it in the daily reset.
- [x] F140 The Guildsman's `GROUP_MELODY` holds four melodies, but its page offers six and the set says "6 Melodies": `melody 4` (Harp) and `melody 5` (Lute) index past the array and throw, and the 120-point set casts four. The port has all six (Harp 9278, Lute 9275).
- [x] F139 `TersisHerald` arms `TEXT_SPAM` once with `getTimers().addTimer`, so the heralds shout one line five minutes after a dragon falls and never again in their four hours, and `DESPAWN_NPCS` cancels it through `cancelQuestTimer`, a different timer list. The port shouts every five minutes until they leave.
- [x] F138 `WeaverOlf` unseals only when `getAdena() > price`, so a player holding exactly the fee is told they lack adena. The port takes the fee from anyone who has it.
- [x] F137 `HermuncusMinion`'s `teleport <id>` takes any id on either list from anyone with 150 000 adena: the awakening check and the level-90 split apply only to the list it draws, so a hand-typed bypass skips both. The port answers only a place the list would offer.
- [x] F136 `SkillCaster.callSkill` rolls the weapon's `ON_MAGIC_SKILL` procs and the augment-option procs once per affected creature. A ground skill's target is the caster standing in for the point (`Ground.java`), and `Single.java` adds the caster for a GROUND skill, twice over: Shadow Snare (11058/11241) with a Magic Hold weapon (Dryad Root on magic) could root its own caster, with two rolls per cast. Poison Swarm (10522) does the same with an augment's attack proc. The user's rule replaces Java's here: only a skill aimed at one chosen creature sets off the weapon, never a mass or a ground skill (`Skill::procs_weapon_skills`, checked once before the proc loop).
- [x] F132 `Hero.computeNewHeroes` looks for the old heroes' hero items through `getAvailableItems(false, false, false)`, which leaves out untradeable items, hero items among them, so an online old hero keeps them until `deleteItemsInDb`'s rows are missed at the next restart. The port destroys them in memory too, sparing the access levels the delete spares.
- [x] F131 `Pet.transferItem` sends the owner an `InventoryUpdate` only when the item merges into a stack the owner already holds, so an item taken from the pet into an empty slot stays out of the client's bag until the next full item list. The port always sends the update.
- [x] F130 `TradeList.addItem` finds the item through `World.findObject`, not the owner's inventory, and never asks whether it is equipped, so a hand-made `SetPrivateStoreListSell` lists another player's item (the sale then fails and locks the store) or the owner's worn gear. The port lists only the owner's unequipped items (R12d).
- [x] F129 `TradeList.privateStoreBuy` sums the purchase's weight and slots into `int`s, so a large enough stack of a weighted item wraps negative and passes `validateWeight`. The port sums them in 64 bits.
- [x] F128 `SendWareHouseDepositList` takes the 30-adena-per-line fee and only then returns when a trade window is open, so the fee is lost and nothing is deposited. The port asks about the trade before taking the fee.
- [x] F127 `RequestChangePetName` sends "Your pet's name can be up to 16 characters in length." for a name under 3 or over 16 characters and names the pet anyway. The port refuses the name.
- [x] F126 `ExShowAgitInfo` is a static packet built once at server start, so every later owner change, auction or clan rename is missing from the clan hall list. The port builds it for each request.
- [x] F125 `PartyMatchingHistoryTable` loads its rows newest first but appends new rooms at the end, so the order flips at every restart, and an overflow drops the oldest entry in memory, which after a restart is the newest room restored from the DB. The port loads oldest first and drops the oldest.
- [x] F124 `Player.updateFriendMemo` writes the raw memo to the DB and filters only the in-memory copy, so after a relog the unfiltered memo (bypass links included) is shown. The port filters before the write and again on load.
- [x] F123 `ExFriendDetailInfo` sends `System.currentTimeMillis()` truncated to an int as the last-access delay of a character in the world. The port sends 0.
- [x] F122 `RequestReplyStartPledgeWar`, `RequestReplyStopPledgeWar` and `RequestReplySurrenderPledgeWar` answer whatever request the player has pending, whatever its kind. The port ignores them, as Salvation's wars need no reply.
- [x] F121 `NotifyTrainingRoomEnd` ends whatever training the account holds, even another character's, and teleports to `_lastLoc` without clearing it, so every later save writes the spot the character entered the camp from. The port ends only the sender's own training and drops the return spot.
- [x] F120 The training camp's `finish` timer goes through `TrainingCamp.onEvent`, which runs the entry checks first, so a trainee who no longer passes them (in a party, a servitor out) is not let out when the time runs out. The port ends the training without the entry checks.
- [x] F119 `JoinClanDailyMissionHandler.processMission` marks the entry `COMPLETED` when its progress is already 1, so a character who joins a second clan before claiming the join-clan reward loses it. The port leaves the entry as it is on a later join.
- [x] F118 `LoginWeekendDailyMissionHandler` opens on Saturday, Sunday or Monday only when `HOUR_OF_DAY < 6 && MINUTE < 30`, so only the first half of each hour before 06:00 counts as the weekend. The port opens it all Saturday and Sunday, and on Monday until the 06:30 reset.
- [x] F117 The counting daily mission handlers' `isAvailable` (boss, fishing, olympiad, quest, ceremony of chaos) promote a `NOT_AVAILABLE` entry whose count reached the mark to `AVAILABLE`, then answer false, so that claim pays nothing and only the next one does. The port pays on the first claim.
- [x] F116 `QuestState.setRestartTime` moves to tomorrow when `HOUR_OF_DAY >= 6`, then sets 06:30, so a daily quest finished between 06:00 and 06:30 skips that morning's reset and waits a full day. The port takes the next 06:30.
- [x] F115 `GameClient.markToDeleteChar` asks `ItemCommissionManager.hasCommissionItems(objectId)`, which compares each listed item's *object id* with the character's id, so a character with items up for sale is never refused deletion as `COMMISSION`. The port refuses a character that has anything listed.
- [x] F114 `Item.isAvailable` tests `!player.isCastingNow(s -> s.getSkill().getItemConsumeId() != _itemId)`, the reverse of what it means: while the player casts any skill that does not consume the item, every item is unavailable (nothing can be listed at the auction house), and an item a cast does consume stays available. The port holds back only the item a running cast consumes.
- [x] F113 `ItemCommissionManager.registerItem` spends the vouchers in one `switch (Math.max(durationType, discountInPercentage))`, so a registration that uses a 15- or 30-day extension together with a 30% or 100% fee discount spends only the discount voucher and gets the extension free. The port spends each voucher the registration used.
- [x] F112 Every `RequestNewEnchant*` packet answers the private-store and trade checks with `ExEnchantOneFail`, the first slot's failure, whatever the step, so a refused second slot, removal or try is reported to the client as a refused first slot. The port sends each step's own failure packet (`ExEnchantTwoFail`, `ExEnchantOneRemoveFail`, `ExEnchantTwoRemoveFail`, `ExEnchantFail`).
- [x] F111 MentorGuide's `onEvent` runs `REMOVE_BUFFS <mentorId>` for any bypass that names it, so a player talking to the Mentor Guide can strip another mentor's mentees of Mentor's Guidance. The timer is its own task in the port and the bypass does not reach it.
- [x] F110 `markToDeleteChar` looks the clan up with `CharInfoTable.getClassIdById`, the character's class id, so a clan leader or member is never refused deletion. The port uses the clan id.
- [x] F109 MentorGuide grants and takes the mentoring skills with `addSkill`/`removeSkill` and sends no skill list, so the client's skill window does not show them until something else refreshes it. The port sends the list.
- [x] F108 `MentorManager.setPenalty` for an offline mentor sets the variable on a new `PlayerVariables` that is never stored, so a mentee who cancels while the mentor is offline leaves no penalty. The port writes the row.
- [x] F107 `ListMenteeWaiting` tests a constant (`1 <= 64 * page && 1 > 64 * (page - 1)`), so page 1 lists every candidate and every later page none, and the count it writes is `size % 64`, 0 for exactly 64. The port pages 64 at a time and writes the page's count.
- [x] F106 `RequestMentorCancel`'s mentee branch tells the mentor the relationship with `_name` was cancelled, which is the mentor's own name, and calls `mentor.getPlayer().sendPacket` with the mentor possibly offline, which throws after the bond is gone. The port names the mentee and skips an offline mentor.
- [x] F105 `MentorPenaltyForMenteeComplete`/`Leave` are multiplied to milliseconds in `int`, which wraps from 25 days. The port multiplies in `i64`.
- [x] F104 The graduation message to the mentee, `YOUR_MENTOR_MENTEE_RELATIONSHIP_WITH_YOUR_MENTOR_S1_HAS_ENDED…`, is given the mentee's own name. The port gives the mentor's.
- [x] F103 `onMenteeLeft` and `onMenteeRemove` take the mentor's skills only when `getMentees(id) == null`, which never happens (it returns an empty list), so a mentor whose last mentee leaves keeps Knight's, Wizard's and Warrior's Harmony. The port takes them when the list is empty.
- [x] F102 `RequestExEnchantItemAttribute` refuses a weapon that already has another element by comparing `getAttribute(elementToAdd).getType()` with `elementToAdd`, which is always equal, so the check never fires: a fire weapon takes water stones, the stones are spent, and the water sits behind the fire, which is the only element a weapon attacks with. The port refuses a weapon carrying any other element, with the message Java meant.
- [x] F101 `AdminElement` reports the new value as `getAttribute(type).toString()`, which throws when that element is gone (a 0 value while others remain, or `none`). The change has already been made, but the GM gets the usage line. The port reports "None".
- [x] F100 `ExChangeAttributeInfo` never sets `_itemObjId`, so the packet always names item 0. The port sends the weapon's object id.
- [x] F99 `RequestChangeAttributeItem` destroys one of whatever item id the client names and only then looks at the weapon: a forged packet spends an unrelated item, and a weapon without an attribute throws after the item is gone. Nothing checks the element either. The port checks first (a change crystal of the weapon's grade, a weapon with an attribute of its own, a real element that is not the current one) and spends after.
- [x] F98 `RequestExRemoveItemAttribute`'s weapon messages (`S1_S_S2_ATTRIBUTE_HAS_BEEN_REMOVED`, `S1_S2_S_S3_ATTRIBUTE_HAS_BEEN_REMOVED`) read an element but get none. The port adds the removed element.
- [x] F97 `ExShowBaseAttributeCancelWindow` prices from its own table, which covers only S, S80 and S84 and keeps the price in a field: an R-grade row shows the row before it (or 0) while the removal charges the R price. The port quotes the removal's own price.
- [x] F96 `setShilensBreathDebuffLevel(2)` (the Adventurers' Guide and Black Judge "weaken" service) applies level 2 over the higher level, and the irreplaceable breath keeps the higher one in force, so the page says the breath was weakened when it was not. The port takes the levels above off first.
- [x] F38 `decreaseShilensBreathDebuff` applies the lower level over the higher one. The debuff is an `irreplaceableBuff`, so `addActive` parks the lower level hidden and the higher stays in force. From level 1 Java says "purified" and removes nothing. Scroll: Recovery never lowers the breath. The port takes the current level off first, then applies the one below; from level 1 the debuff is gone.
- [x] F39 `AddPcCafePoints` sends `ExPCCafePointInfo(currentPoints, upgradePoints, 1)`, the old total as the total and the new total as the amount added. The port sends the new total and the amount.
- [x] F41 The single-target traps (Fire, Binding, Oblivion, Explosion: `ENEMY` + `SINGLE`) trigger on `getTargetsAffected(trap, trap)`. Java's `Single` scope answers with the trap itself, so they went off a second after being laid and their `ENEMY` cast at themselves failed. The port waits for the nearest non-friend within the template's aggro range and casts at it.
- [x] F42 Detect Trap, Find Trap and Flare sweep `AffectObject.INVISIBLE` (`isInvisible()`), but a trap hides through `canBeSeen` and is never invisible, so they reached no trap. The port's `INVISIBLE` also takes a trap the caster cannot see.
- [x] F95 `restoreSkills` drops the ability skills the points spent do not cover with `removeSkill(skill, false)`, which keeps their `character_skills` rows: every login loads them and drops them again, until a reset. The port saves the book, so they go for good the first time.
- [x] F94 Hardin's `try_<classId>` re-awakens into whatever class id the bypass names: the list it offered is not checked again, so a hand-made bypass reaches another awakening group, an unawakened class or the class already held, for one Chaos Essence. The port takes only a class the list offers.
- [x] F93 `RequestAcquireSkill`'s REVELATION_DUALCLASS learn refuses only a subclass that is not the dual class, so a player on the base class learns the dual class's revelation skills into the base class's book and the dual-class variables. `RequestAcquireSkillInfo` and the Monk of Chaos both require the dual class. The port's learn requires it too.
- [x] F92 Raina's replace and change menus list the dual class's slot with the ordinary ones, and replacing it there (`modifySubClass(index, classId, false)`) turns the dual class into an ordinary subclass, though the page says dual classes can't be reset. The port lists and takes only the ordinary subclass slots.
- [x] F91 Raina checks a menu's gates (transformed, summon, race, Q10385/Q10472, every subclass at 75, slots, inventory, certificate) only when it opens the class list. The steps behind it (`menu_select` asks 1, 4, 9) take whatever `ask`/`reply` the client sends: adding a subclass skipped the quest and level gates, and replacing or changing one took any class id, an awakened or Ertheia class included. The port re-runs the menu's gates at every step and takes only a class the list would offer.
- [x] F90 The daily vitality reset (`resetVitality`) adds the refill to the active subclass twice (once through `setVitalityPoints`, once through the slot loop) and never to the base pool banked while a subclass is active. The port refills each pool once: the live one, the banked base, and every other slot.
- [x] F89 `Q10742_AFurryFriend`'s start button (`33952-03.htm`) answers at any step: pressed again it re-rolls Ricky's cave and sends another Ricky down Leira's route. The port answers it only while the quest is new.
- [x] F88 `Q10745_TheSecretIngredients` stores its kill counter only below 3, so it stays at 2 and every kill after the third spawns another Dolkin in the Karaphon Habitat. The port spawns him once.
- [x] F87 `Q10745_TheSecretIngredients` hands out the secret ingredients and sets cond 2 on a Karaphon kill at any step, so a Karaphon killed at cond 3 sends the quest back to cond 2. The port does it at cond 1 only.
- [x] F86 `Q10734_DoOrDie`'s Adventurers' Guide Apprentice `doCast`s seven melodies and a harmony back to back. Each cast after the first finds the guide still casting (the cast phases run on the thread pool even at hit time 0) and is refused, so only Horn Melody lands. The port applies all eight, as Q10541's guide does.
- [x] F85 Four Ertheia start buttons hand out their starting items on every press: Gereth's recommendation (`Q10733_TheTestForSurvival`, `33932-02.htm`), Grakon's note (`Q10738_AnInnerBeauty`, `33947-04.htm`), Evna's weapon supply box (`Q10739_SupplyAndDemand`, `33935-03.htm`) and Sivanthe's ten honey jars (`Q10741_ADraughtForTheCold`, `33951-03.htm`). The port answers them only while the quest is new.
- [x] F84 The Faeron Training Grounds (`FaeronTrainingGrounds1`/`2`, for 10735/10736) spawn a stage's two monsters only as the stage begins. A player who leaves at cond 2, 4 or 6, or whose empty instance closes after its 10 minutes, comes back to a new instance with nothing to kill, and the quest is stuck. The port respawns the stage's pair when the player talks to the teacher and none of it is alive.
- [x] F83 `Q10734_DoOrDie`'s `other_buffs` button buffs at any step, though only the guide's cond 4/5 page offers it. The port answers it at cond 4 and 5.
- [x] F82 `Q10734_DoOrDie` and `Q10737_GrakonsWarehouse` check their start restrictions (the previous quest done, the level range) in the talk only; their start buttons (`33942-03.htm` / `33943-03.htm`) check nothing, so a sent bypass starts either quest without them, and 10737's re-gives its support box on every press. The port's buttons check the restrictions and answer only while the quest is new.
- [x] F81 `Q10362_CertificationOfTheSeeker`'s Chesha button (`33449-03.html`) sets cond 2 from any step. Pressed again at cond 3 it sends the quest back to the hunt with both counts full; the finishing check (`== 10` on the count after the kill) can then never pass, and the quest is stuck. The port moves only cond 1.
- [x] F80 `Q10330_ToTheRuinsOfYeSagira`'s reward button (`32977-02.html`) asks only that the quest be under way, so Lakcis pays at cond 1, before Mila. The port pays at cond 2.
- [x] F79 `Q10544_SeekerSupplies`'s supply and reward buttons check no step: a box can be drawn out of turn, and the race master's reward (`32153-03.html`: leather armor, two earrings, a necklace and experience) pays again on every press, the quest finished or not. Trevor's reminder page answers a human (cond 5) only. The port answers each button at its own step and the reminder for every race.
- [x] F78 `Q10543_SheddingWeight`'s reward button (`30005-03.html`) checks nothing, so Wilford's six weapons and the experience pay again on every press. The port pays once, at cond 1.
- [x] F77 `Q10542_SearchingForNewPower`'s Toyron button (`33004-02.html`) answers with Shannon's reward page (`32974-08.html`). The port shows Toyron's own page.
- [x] F76 `Q10542_SearchingForNewPower`'s accept button (`check`) hands out 100 shots on every press, whatever the quest's state. The port answers it only while the quest is new.
- [x] F75 `Q10541_TrainLikeTheRealThing`'s `buff` event checks no step, so the Adventurers' Guide's buffs come from the button at any time. The port answers it at cond 3 only.
- [x] F74 `Q00620_FourGoblets`'s Sealed Box openings: the Chamberlain's (`19`) takes a box without checking for one, and in its fourth roll branch a misplaced brace hands out an A/B/S weapon enchant scroll every time, on top of any armor scroll; Ghost of Wigoth's (`11`) never shows its nothing-inside pages (`reward == 0` hangs off the roll chain). The port opens a box only when there is one, with Wigoth's table for both, and shows the empty-box pages when nothing came out.
- [x] F73 `Q00620_FourGoblets`'s 1000-relic recipe trade gives `qs.getInt(event)`, a variable never set, so item 0. The port gives the recipe the button names.
- [x] F72 `Q00620_FourGoblets` gives a boss's goblet to `getRandomPartyMember(killer, 3)`, but the quest has only conds 1 and 2, so no goblet ever drops and the quest cannot be finished. The port gives it to a cond-1 party member within Java's 1000 of the boss.
- [x] F71 `Q00662_AGameOfCards`'s Klump answers a just-accepted player (cond 1, no hand) with the no-quest page, and after a game (cond 0) always with "you haven't collected 50 Red Gems", even holding 50; the play button is only reachable through the rules pages' `return`. The port answers a talk with no hand in play as `return` does, by gem count.
- [x] F70 `Q00421_LittleWingsBigAdventure`'s `onKill` spawns 20 Soul of Tree Guardians but orders the dead tree, not them, to attack the killer, so the ambush stands idle. The port sets each guardian on the killer.
- [x] F69 `Q00420_LittleWing` sends a Shamhai hunter after Lesser Basilisks only (`drake_hunt` holds one id), though its egg table gives Shamhai eggs for Basilisks too and it registers them for kills. The port counts any monster whose egg is the hunted drake's.
- [x] F68 `Q00622_SpecialtyLiquorDelivery`'s Jeremy calls `takeItems(player, -1, SPECIAL_DRINK_PRICE)` with its arguments swapped, so the five payment slips are never taken. The port takes them.
- [x] F67 `Q00617_GatherTheFlames` runs `31539-04`, `31539-06` and `32049-02` through Vulcan's 1000-torch random payout: "I don't want to trade" and "I want to continue collecting" pay out (or answer no-quest under 1000), and Rooney's "Receive reward again" sells 1000 torches at random instead of reopening his 1200-torch list. The port shows `31539-06` as a page and answers the other two as talking to Vulcan or Rooney does; only "Let's trade" pays.
- [x] F66 `Q00643_RiseAndFallOfTheElrokiTribe` keeps Karakawei's `isFirstTalk` as a field on the quest singleton, so his introduction plays once per server and every later visitor is greeted "You are the adventurer from earlier". The port keeps the flag per player, as a quest variable.
- [x] F65 `Q00126_TheNameOfEvil2`'s Bone Powder event (`32122-7.html`) and Mushika's reward event (`32114-3.html`) check nothing, so a replayed bypass gives more powder, or the whole reward again even after completion (`getQuestState(player, false)` returns the completed state). The port answers them only at cond 17 and 23, where their buttons appear.
- [x] F64 `Q00125_TheNameOfEvil1`'s Balu Kaimu answers past his step with Ulu's page `32119-18.html` (a copy-paste slip); the quest ships Balu's own `32120-18.html`, which the port shows.
- [x] F63 `Q00125_TheNameOfEvil1`'s `onKill` picks a cond-3 party member but gives the claws and bones to the killer, and sets the member's cond 4 from the killer's counts. The port gives the drop and the cond to the member picked.
- [x] F62 `Q00110_ToThePrimevalIsle` shows no page on accept (`31338-05.html`) or on the reward (`32113-04/05.html`), and Anton's in-progress talk names `32113-06.html`, which the quest doesn't ship. The port shows the accept and reward pages, and Anton answers with his own `31338-06.html`.
- [x] F61 `Q00109_InSearchOfTheNest`'s `onEvent` returns a constant `null`, so none of its four steps (accept, the note, Pierce's thanks, Kahman's payout) shows its page. The port shows each page when its step applies.
- [x] F60 `Q00043_HelpTheSister` and `Q00044_HelpTheSon` give the Pet Ticket on their last event without checking the cond (`Q00042_HelpTheUncle` checks for 5), so the reward could be claimed at any point of the quest. The port checks for cond 5.
- [x] F59 `Q00036_MakeASewingKit` asks for 180 Iron Ore and 360 Cokes (its pages and its `takeItems`) but checks for only 10 of each, so ten of each made the kit and took what there was. The port checks for 180 and 360.
- [x] F58 `Q00034_InSearchOfCloth`, `Q00035_FindGlitteringJewelry` and `Q00036_MakeASewingKit` pick a random party member on the right cond, then give the drop to the killer and count the killer's, so a killer off the quest collected the items and the member picked never advanced. The port gives the drop to the member picked.
- [x] F57 `Q00033_MakeAPairOfDressShoes`: Ian answers "go see Woodley" at cond 4, which the quest never sets, so once paid (cond 5) he had nothing to say. The port answers at cond 5.
- [x] F56 `AirShipController`'s "register" answers a missing licence with "you don't have enough Energy Star Stone": it reuses the summon line, item and all. The port names the licence.
- [x] F55 `AirShipManager.removeAirShip` stores the licence's fuel in the database before copying the ship's fuel into it, so the database always held the previous flight's fuel. The port stores the ship's.
- [x] F54 `AirShipGludioGracia.broadcastInGludio`/`broadcastInGracia` look for the Flight Device once and keep the answer, even none: a device not spawned yet at the first announcement silenced that dock for good. The port looks it up at each announcement.
- [x] F53 `HandysBlockCheckerManager.onDisconnect` runs only for a player in a running match; one who logs out in the lobby stays on the roster, and the match starts with them. The port drops lobby players too.
- [x] F52 `ExCubeGameEnd` sends `_isRedWinner`, which a tie or an abandoned match never sets, so it named the previous match's winner. The port resets it per match.
- [x] F51 `ArenaParticipantsHolder.checkAndShuffle` moves `needed + 1` players, one too many (four against one became one against four), and indexes the list it is shrinking, which throws past its end and so the match never starts. The port moves half the difference.
- [x] F50 `RequestExCubeGameReadyAnswer` counts any answer, from anyone and any number of times, toward an arena's start vote; `RequestExCubeGameChangeTeam` puts a player who never registered onto a side, past every registration check. The port lets only rostered players vote, once each, or change side.
- [x] F49 `HandysBlockCheckerManager.removePlayer` calls `endEventAbnormally` whenever a side empties, also in the lobby, so one player leaving sent everyone still queued to Handy without their buffs. Only a running match ends now.
- [x] F48 `Doppelganger.thinkCombat` calls `doAutoAttack`, which has no range check, so a clone that followed its summoner away still hit the target from up to a region off. The port swings only within the clone's reach.
- [x] F47 "In retail, doppelgangers disappear when summoner teleports" is written as the clone's own `onTeleported`, which a clone never reaches. The port removes a summoner's clones when the summoner teleports (`teleToLocation`, not a skill dash).
- [x] F46 `SummonHallucination` calls `setSummoner` but never `addSummonedNpc`, so `Player.doDie`'s "delete my Doppelgangers" loop never finds them. The port lists them, and they go when the summoner dies.
- [x] F45 `Doppelganger.doAttack` and `Trap.doAttack` call `sendDamageMessage` on top of the one `Creature.reduceCurrentHp` already sends, so every hit was announced twice. The port sends it once.
- [x] F44 `Player.teleportBookmarkGo` sends "My Teleport Scroll disappeared" before looking the bookmark up, so an unknown id says the scroll is gone while nothing is taken. The port sends it only when it takes the scroll.
- [x] F43 `Attackable.addDamageHate` skips hate whenever the attacker's *owner* has a triggered trap, so for the half second a trap was going off, the owner's own hits made no hate either. The port skips hate only for the triggered trap itself.
- [x] F40 `TeleportToPlayer` copies `checkSummonTargetStatus` without its `isOnEvent()` term, so anyone could jump into a TvT arena to a participant. The port runs the whole check.
- [x] F37 `LimitSkill`'s cuts are fixed totals written for 30-second buffs, so Limit of Sigel 1's "decrease by 20%" (24 s) lengthens the 15-second Protection of Faith and Nine Aegis. The port never lengthens a buff.
- [x] F27 Ultimate Servitor Share (11288) is `isSharedWithSummon`, so the summon gets its own copy. Java pumps that copy in the summon's own effect pass and again in the owner's `ABILITY_CHANGE` pass, sharing every stat twice. The port folds the share only from the owner's buff, so it lands once.
- [x] F26 `TransferDamageToPlayer` (Shield of Faith 528): Salvation's `PlayerStatus.reduceHp` takes the share off the caster's CP and then the **whole** share again off HP. The HP part goes through `reduceCurrentHp`, whose damage-taken modifiers push the capped share past its `currentHp − 1` cap. The port charges HP only what CP did not pay, straight to the pool, as the Essence handler does.
- [x] F25 `KnockBack` and `AirBind` gate the chain-skill offer on `getSkillRemainingReuseTime(chainSkill) == -1`, passing the bare skill id where the reuse map is keyed by hash (`id × 2³² + level`). The lookup never matches, so a chain skill on cooldown is offered anyway. The port checks the chain skill's reuse at the player's own learned level.
- [x] F24 An instant `KnockBack` adds its victim to `ACTIVE_KNOCKBACKS`, and only `onExit` removes it, which an instant effect never reaches. Once pushed, a creature can never be knocked back again until a restart. The port releases the hold after `max(300, delay + animationSpeed + 200)` ms, as the Essence handler does.
- [x] F23 `BeastFarm.onSkillSee` writes the caster into `_feedInfo` before it checks that a grown animal is fed by the player who raised it, so the check always passes and anyone can finish raising someone else's animal. In the port, a raised animal keeps its feeder.
- [x] F22 A Freya tamed beast keeps following an owner who logged out, and its food check keeps eating from the offline owner's bag. In the port, the beast leaves with its owner.
- [x] F21 `DisableTutorial` does nothing on Salvation. `Tutorial.onPlayerCreate` only skips writing `TUTORIAL = 0`, and `onPlayerLogin` reads an unset variable as 0, so the window still opens. The port skips the login hook when the setting is on.
- [x] F20 At boot `SpawnTemplate.spawnAll` places every default group and `DayNightSpawns.onSpawnActivate` then runs `manageSpawns`, whose `spawnAll` makes `count` new spawns again. Salvation's day/night groups mostly spawn by default (205 of 236), so the current phase stands twice and the other phase stands until the first day/night change. At boot the port despawns the out-of-phase groups and spawns only the in-phase groups not already standing.
- [x] F19 `AdminBuffs.showBuffs` keeps a skill's first entry's *remaining* time, but a repeat of the same skill stores `max(getAbnormalTime(), stored)`, mixing total duration into a remaining-time column. The port keeps the longest remaining time.
- [x] F18 `RegenHPFinalizer`/`RegenMPFinalizer` multiply a clan member's regen in their own hall by the function's raw value, and Salvation's `ResidenceFunctions.xml` values are percents (HP 200–1000, MP 500+), so a level-1 function gave 200× HP regen. The port reads them as percent of base, as Java's castle branch does (200 → ×2).
- [x] F16 `SiegeFlagStatus.reduceHp` has no `else`, so an advanced HQ (skill 326) takes `value/2 + value`, 1.5× damage: the noble upgrade is worse than the basic camp. The port halves.
- [x] F277 `FriendPc`'s last line, for a caster that belongs to no player, returns `target.isAutoAttackable(creature)`; `Friend` has `!` there, so a monster's `FRIEND_PC` skill would pick exactly the players it may attack. The port keeps `Friend`'s line.
- [x] F17 Salvation's `ShadowWeapons/exchange_d.html` links multisell 306893001, which Salvation does not ship, so a player holding only D-grade coupons cannot exchange them. The dist now carries 306893001 as the D-coupon entries of Salvation's own combined list, 306893003.
- [x] F14 `requestReward` pays whenever `isLevelUpMission()`, which the level handler always answers true, so any clan member could claim every main-class level reward (reputation, fame, item) at any level. Pay only once the level is reached.
- [x] F15 Java's `deleteCharByObjId` leaves `character_daily_rewards`, so a reused object id inherits completed missions. Delete it with the character. (The port's own `delete_char` deleted only the `characters` row; it now clears every table Java clears.)
- [x] F13 `getSiegeSkills(noble)` adds Build Advanced Headquarters (326) for a noble, so `removeSiegeSkills` strips it from a noble ex-leader, though 326 is also an `autoGet` noble-tree skill. It stays lost until relog. Leave 326 to the noble tree.

**Clan missions (`DailyMissionData`) — done 2026-12-06.**
- **Data:** `DailyMissionData` loads `data/DailyMission.xml`'s 24 rewards, all on the `level` handler: 3001–3012 main class (Lv 99–110), 3013–3024 dual class.
  - Only the `level` handler is ported. The other nine Java registers are used by no shipped reward; a reward naming one loads with no handler, as an unregistered name does in Java.
- **State:** `character_daily_rewards` rows load with the character into `DailyMissionEntries` and are upserted on change (Java `REPLACE INTO`). The claimed one-time ids live in `DAILY_MISSION_ONE_TIME` (comma-joined), the repeatable claims in `DAILY_MISSION_COUNT`.
- **Packets:** ex 0x142 answers `ExPledgeMissionInfo` (0x1E0) with the displayable missions, then `ExPledgeMissionRewardCount` (0x1E1: claims of 16, 18 for a noble). Ex 0x143 (PlayerAction flood slot) claims every displayable, unclaimed mission under the id and answers each row, then the count.
  - With no clan, Java's info packet writes nothing; the port sends none.
- **Rewards:** -200 is clan reputation (SM 4695), -300 fame (clamped, SM 3764, UserInfo), anything else an item with "You have obtained".
- **Level hook:** `ON_PLAYER_LEVEL_CHANGED` makes a clan member's reached missions available, and sends the row and the count.
- **Wednesday reset:** clears `DAILY_MISSION_COUNT` online and in the DB. Java never resets the entries themselves.
- **Not needed:** Java's 300 ms `RewardRequest` lock (the game loop is single-threaded and a claim is recorded before the next packet).
- **Gaps:** the port has no dual class, so the dual missions never show. Java's honorable noble (20 claims) has no counterpart.
- **Fixed:** F14 (level rewards claimable at any level), F15 (character delete).
- **Found:** 11 `char_persistence` failures came from b8458176f, which caches the list (`CharactersLoaded`) before `CharacterCreated`; the tests expected the old order. They read the current order now.

**Clan announcement — done 2026-12-06.** `RequestExPledgeAnnounce` (ex 0x14B) answers `ExPledgeShowInfoUpdate` and then `ExPledgeAnnounce` (0x1EA). `RequestExPledgeAnnounceSet` (ex 0x14C) lets the clan leader set the clan notice and its flag. Anyone else gets SM 794 (F12; Java had no privilege check).
- It is the same `clan_notices` row the community board edits.
- `storeNotice` cuts a notice longer than 8192 characters to 8191.
- Java stores twice; the port writes the final row once.
- The commons reader gains `read_sized_string`.

**Clan contribution — done 2026-12-06.**
- **Scores:** each member has a weekly `CLAN_CONTRIBUTION`, capped at `ClanContributionRequired`, and a running total. Both are player variables.
  - A raid boss's raid-point split adds `ClanContributionRewardForRaid`. A clan-war kill adds `…ForEnemy` to the killer (F7; Java credited the victim).
  - SM 1267 (verified) reports each gain.
- **Packets:** ex 0x13E–0x140 answer `ExPledgeContributionRank` (0x1D9) and `ExPledgeContributionInfo` (0x1DA).
  - The reward sits on the Transaction flood slot and pays `ClanContributionFameReward` up to five times a week (F10; Java never reset the count).
- **Wednesday reset:** every member, online or offline, moves both scores to the previous-cycle keys and clears the weekly one (F9; Java's offline rename left `…_TOTAL_PREVIOUS` unset and piled up old rows).
- **Rank:** any cycle but 1 shows the previous cycle (F11; Java wrote no scores, breaking the rows).
- **Leaving** deletes the leaver's `CLAN_CONTRIBUTION` and `…_TOTAL` only (F8). Java's two unfiltered deletes wiped them for every character in the DB.
- **Deviation:** Java reads an offline member's four values from the DB on the first rank request and caches them for good, apart from the copy at logout. The port loads them with the clan and applies every DB change Java makes (logout, the reset, the wipe). A rank opened after such a change shows the new values where Java shows its first read.
- **Fame is clamped** to `MaxPersonalFamePoints` (0 on this dist), here and in the clan shop. On the shipped config the reward pays nothing and fame products can't be afforded, as in Java.

**Clan shop — done 2026-12-06.**
- **Data:** `ClanShopData` loads `config/ClanShop.xml`'s 13 products in file order. A product whose item has no template is dropped, as in Java.
- **List:** `RequestExPledgeItemList` (ex 0x149) answers `ExPledgeItemList` (0x1E8). A product is locked (state 0) below its clan level and available (2) otherwise.
- **Buy:** `RequestExPledgeItemBuy` (ex 0x14F) answers `ExPledgeItemBuy` (0x1EF): 1 for a bad count or product or a clanless buyer, 2 when locked, 3 for weight, slots, adena or fame.
  - Adena goes through `reduceAdena`'s update and SM, and fame is taken (clamped, as `setFame`) with a UserInfo broadcast.
  - The item comes with "You have obtained".
- **Weight and slots** count what is bought, `count` lots of the product (F6). Java multiplied by a count-0 `TradeItem` and checked nothing.

**Clan mastery and development points — done 2026-12-06.**
- **`clan_variables` is now live:** loaded with each clan, and each change written straight through (`SaveClanVariable` deletes then inserts, because the table has no key).
  - Java flushes on `ClanVariablesStoreInterval`, one minute after a `storeMe`, and at shutdown.
  - As in Java, a dissolved clan's rows stay.
- **Data:** `ClanMasteryData` loads the 16 nodes. A node with an unknown skill is dropped, as in Java.
- **Packets:** ex 0x144–0x148 (mastery info, set and reset; skill info and activate), answered with `ExPledgeMasteryInfo` (0x1E2) and `ExPledgeSkillInfo` (0x1E6). A node costs reputation and one development point; points are `level - 4`. The reset costs 10000.
- **Timed skills:** the five timed mastery skills (19538–19542) last 15 days.
  - Their removal timers are kept on the clan. They are rebuilt at load from the stored end times (a past one is due at once), and a 1 s sweep fires them.
  - `Clan.removeSkill` is ported as `remove_clan_skill`.
- **Java bugs fixed (F1–F5):**
  - The node is looked up before the points check.
  - A switch-off comes before the price and prerequisite checks and sends the updated skill info.
  - A switch-off cancels the skill's timer.
  - A timed skill that expired while the server was down is removed at the first sweep.
  - The "development" typo is fixed. The other refusals are Java's `sendMessage` texts.
- **Not ported:** `ExPledgeSkillActivate` (0x1E7), which Java never sends.

**Clan levels (`ClanLevelData`) — done 2026-12-06.**
- `ClanLevelData` loads the 16 rows (levels 0–15). Test worlds load the real file too, because every join path reads its caps.
- **Levelling:** `Clan.levelUpClan` spends reputation instead of the Interlude SP, adena and Blood Mark ladder.
  - The cost is the current level's `exp`; there is no level-up past 15.
  - It sends SM 1787 and then `changeLevel`, and ends with `ExPledgeShowInfoUpdate` (0xFE 0x1DF) to the leader.
  - The village master keeps its 5103 flourish. `RequestExPledgeLevelUp` (ex 0x141) runs the same flow without it.
- **`changeLevel` order now follows Java:** the leader's siege skills and the level-5 line come first, then the clan-wide level line and `PledgeShowInfoUpdate`.
  - Removed the port's own per-member pledge-class recompute and UserInfo broadcast, which Java doesn't have (added 2026-07). A crown that the new level would change now shows at the member's next login.
  - Below level 5 the online leader loses the siege skills (`removeSiegeSkills`, added 2026-12-06).
- **Member caps:** `commonMembers` caps pledge type 0 and `eliteMembers` caps every other type, replacing `getMaxNrOfMembers`.
  - Invite, open-join and reorganize read them.
  - A full unit of any type answers SM 1835 with the clan name, where Interlude's sub-units answered "The clan is full".
  - The academy bound is Salvation's: Lv 75 or third class.
- **`RequestPledgeReorganizeMember`** moves only the named member (Interlude swapped two).
  - It gates on the target type's cap; the SM carries "Common Members" or "Elite Members".
  - It no longer checks that the sub-unit exists. Moving an online member into a type the clan lacks founds an "ELITE" unit led by the clan leader (`Player.setPledgeType` → `createSubPledge`).
- `//pledge setlevel` accepts 0–15 (`getMaxLevel`), not 0–11.
- **Sub-unit verbs removed (2026-12-06):** Salvation's `VillageMaster` has no `create_academy`/`create_royal`/`create_knight`/`rename_pledge`/`assign_subpl_leader`, so `clans/sub_pledge.rs` and its three model helpers are gone.
  - A unit is founded only by `Player.setPledgeType`: joining (invite accept) or being moved into a type the clan lacks creates the "ELITE" unit, led by the clan leader. One helper, `found_sub_pledge`, serves both.
  - Java trusts the client's invite type. The port's guard now drops any type that is no `Clan.SUBUNIT_*`. Before, it dropped any unit the clan hadn't founded, which would now make the academy unreachable.
- **Siege skills (2026-12-06):** the set is Salvation's `getSiegeSkills`: Imprint of Light, Imprint of Darkness and Build Headquarters.
  - The port's Interlude extra, the castle owner's two Outpost skills (844/845), is gone.
  - 326 stays with the noble tree (F13).
  - A leader change (`setNewLeader`, the GM and delegated paths) moves them from the ex-leader to the new one at level 5 or more. A leaving leader already lost them with the clan skills.

**Ensoul, part 1 (data, persistence, skills, item block) — done 2026-10-30.** `EnsoulData` loads the 742 options, 104 stones and 10 fee grades. It keeps Java's `put`-per-`first` quirk: C's second block replaces its first, so C keeps only the practice-gemstone fee. Items carry two regular slots and one special slot. They load from `item_special_abilities` and are rewritten with the item on every flush. The data half of Java's restore (equipable, known option, position under the template's slot count) runs in `from_char`. An equipped ensouled weapon's skills go into the transient `OptionSkills`, and the conditioned passive pump now reads that component, so their stats come from the pump. The equip listener's expertise gate (`crystalType.isGreater(expertiseLevel)`) now covers augment bonuses too, which the port had been applying regardless. The enter-world apply has no gate, as in Java. The item block sets `SOUL_CRYSTAL` (0x10).

Known gaps:
- Ground items keep neither augment nor ensoul, so the `DropItem`/`SpawnItem` count byte stays 0, and a dropped ensouled weapon loses its options. Augments already had this gap.
- Mail rows carry neither augment nor ensoul.
- Clan warehouse rows skip the restore filter, and the clan warehouse store doesn't rewrite them.
- The equip listener's other grants (item skills, enchant stats) aren't ported, so they have no expertise gate yet.

**Ensoul, part 2 (the windows and the two requests) — done 2026-10-30.** This covers:
- the `show_ensoul_window`/`show_extract_ensoul_window` bypasses;
- `RequestItemEnsoul` (0x108) and `RequestTryEnSoulExtraction` (0x128);
- `ExEnsoulResult` and `ExEnSoulExtractionResult`.

Java quirks kept:
- Frozen only complains and carries on.
- The slot-count gate reads the last entry's type.
- An invalid entry aborts the loop after the earlier entries have landed, and nothing is sent.
- A mystic entry at position 2 throws on a grade that has a fee block.
- The fee follows the entry's type, but the slot follows the stone's type.
- Extracting regular slot 0 moves slot 1 down without re-granting its skill.

No grade on this dist has a `<remove>` fee, so extraction always stops at Java's empty-fee return.

**Multisell: ensoul and the maintain-enchantment display — done 2026-10-30.** Java read at the pinned `368d1d560b0`.
- **`MultiSellList` rows** write Java's `itemEnchantment`: the paired item, or for a `maintainEnchantment` list without one, a display-only stand-in. The stand-in is the first ingredient whose first instance in the bag is equipable and not worn. The row writes its enchant, augment, elemental ("none": attack type -2) and soul crystal blocks. Products (maintain lists only) and ingredients of the same item kind write them too.
- **`MultiSellChoose`** reads the two soul crystal arrays and closes the window on an unknown id. For a paired row it checks the echoed augment, elemental block and options against the row's snapshot.
- **Java's option match is one-way, kept:** the echo must contain every option on the item, but extra options pass, and the product receives the echoed set through `addSpecialAbility`. A client can add options to an upgrade for free, within the product's slot counts.

Known gap: the buy store (`SetPrivateStoreListBuy`) still discards the wanted line's augment, elemental and soul crystal values. Java stores them on the `TradeItem` only to show them in the store's lists; `TradeList` never checks them.

**Agathions, part 1 (AgathionData and the charm skills) — done 2026-12-06.** `AgathionData` loads the 380 charms with Java's per-line `return`s. A worn charm grants its sub skills from any of the five slots, plus its main skills from the first slot only, at its enchant level. Java grants them with `addSkill(skill, false)`, so they go into the transient `OptionSkills`. A passive whose PASSIVE conditions fail is skipped. These grants come from `setPaperdollItem`, not `ItemSkillsListener`, so they have no expertise gate. Enchanting a worn charm (scroll or `//set<slot>`) swaps the old level's skills for the new one's. Enter-world re-applies them, and unequip or destroy removes them. Removal is by skill id whatever the slot, as in Java.

**Item skills by type (`ItemSkillsListener`) — done 2026-12-06.** Item `<skills>` lines now keep their type, `type_value` and `type_chance`. `item_skills` stays the NORMAL list that the use-item paths read; the other types go in `typed_skills`. `Inventory` notes each paperdoll move and the game loop replays the listener for them, in order, against the paperdoll as each move saw it. The listener's work:
- grants the NORMAL skills and the ON_ENCHANT skills the enchant reaches, behind the expertise gate and the passive-condition check, into `OptionSkills`;
- stamps the equip reuse (`equip_reuse_delay` and `ItemEquipActiveSkillReuse`) and sends `SkillCoolTime`;
- fires ON_EQUIP/ON_UNEQUIP on the wearer, except from agathion slots 2–5;
- removes skills on unequip unless a copy of the item is still worn;
- hands back the other worn items' NORMAL skills when armor comes off;
- drops ON_ENCHANT passives whose conditions now fail.

An enchant does not re-run the listener; a worn armor's enchant success adds its ON_ENCHANT skills, as `RequestEnchantItem` does. `//set<slot>` now unequips, sets and re-equips, as Java's `AdminEnchant` does. Enter-world replays the restore-time listener with expertise NONE, then `giveSkillsToOwner`'s passives, and re-sends `SkillList` when they granted anything (the agathion skills of part 1 were missing from it).

Still open then, now done in R3 (2026-12-14).

**Agathions, part 2 (the summoned agathion) — done 2026-12-06.** `Player.agathion_id` is set by `SummonAgathion` (on the target) and cleared by `UnsummonAgathion` (on the caster, only when one is out). Each sends `ExUserInfoCubic` (FE 0x157, now also sent on every cubic change, as Java does) and re-broadcasts `CharInfo`, which carries the id. `OpNeedAgathion` reads it; `OpAgathionEnergy` stays Java's `return true`. Death and the Olympiad's `cleanEffects` clear it silently; the Olympiad's `removals` clears it and broadcasts `UserInfo`. The id is not saved: a worn charm's ON_EQUIP summon fires again at login through the restore-time listener.

Not ported: the `ON_PLAYER_SUMMON_AGATHION`/`UNSUMMON` events, whose only listeners are the Rudolph's Blessing event and Q500 (quests are deferred). The Ceremony of Chaos unsummon came with R21.

**The recipe craft model — done 2026-12-06.** Interlude's `RecipeManager` flow is gone, including the staged `AltGameCreation` craft, its `CraftPass`/`CraftFinish` tasks and the six `AltGameCreation*`/`CraftMasterwork*` config fields. Salvation has none of them. The craft is now `RequestRecipeItemMakeSelf` / `RequestRecipeShopMakeItem` over `RecipeHolder`:
- **Checks:** the manufacturer must have more than each `<statUse>` cost (`<=` refuses, MP included), and the requester must hold the materials. `doCraft` checks both again, spends the costs (CUR_HP/MP/CP, EXP, REPUTATION), and destroys the materials.
- **Rolls:** first Lady Luck (`Player.tryLuck`). If she doesn't smile, the recipe's rate plus the offering bonus plus `CRAFT_RATE` must beat `Rnd.get(100)`. On a success, `CRAFTING_CRITICAL` (Crafting Mastery 10312) gives the product twice. The product is drawn even on a failure, and the shop messages name it. Products come with "You have obtained", as `addItem(CRAFT)` sends.
- **Offerings:** the client's trailing offerings are read. They must be in the bag, in count, and destroyable. Their reference-price worth, divided by `maxOffering` in whole steps (Java divides two longs), times `maxOfferingBonus`, raises the rate. No recipe on this dist takes offerings.
- **Shop:** the buyer's price must match the shop's, within 250 units 2D in the same instance; the adena moves as a `transferItem`. `RecipeItemMakeInfo`/`RecipeShopItemInfo` carry the outcome (-1 while browsing), the price and the offering pane.
- **The other recipe packets** got Salvation's guards:
  - Book open/destroy refuse while casting, manufacturing or trading. Destroy also drops the recipe's shortcuts.
  - The workshop setup refuses while casting, fighting, duelling or in a no-store zone. A rejected list closes the store with SM 1578. A quest recipe, a price over `MaxAdena` or an over-long title is refused or punished, as in Java. Quitting stands the owner up.
  - The craft skills open the book with their own two guards.
- `Player.isCrafting` is never observable, because a craft finishes inside its packet. Its checks (and the offline-craft logout gate) are left out.
- **Lady Luck's quirk, kept:** the clover's reuse check reads a timestamp that the trigger cast never sets (it only `disableSkill`s), so she can smile on every roll.
- `tryLuck` is also wired into enchant, Plunder and the LUCKY drops (R4).
- **Gaps:** `isProcessingTransaction` cannot see a trade request the player sent themselves (the port keeps no request timer). `setReputation`'s guard wake-up is not ported. A `<statUse>` other than the five that `doCraft` spends reads 0, which only matters if a recipe ever uses one; this dist uses only CUR_MP.

**Enchant item options — done 2026-12-06.** `EnchantItemOptionsData` is loaded into each `ItemTemplate.enchant_options` (level → three option ids), so the item block writers can see it without `GameData`:
- **Loader quirks, kept:** a level is filed by the first known option on its line, and a later line for the same level changes nothing. An unknown option id abandons the rest of the item but keeps what was already filed. A repeated item id adds to the same table. The dist has 82 entries for 71 items.
- **Runtime (`items::enchant_options`):** `applyEnchantStats` / `clearEnchantStats`. The options applied are recorded per item on the wearer (`AppliedEnchantOptions`), so a destroyed, dropped or re-enchanted item clears what it gave. Calls follow Java's:
  - equip applies, behind the listener's expertise gate;
  - unequip, destroy and a worn-item drop clear;
  - a scroll enchant on a worn item swaps the options for the new level's;
  - enter-world applies every worn item's options, with no grade check.
- **Packets:** the item block sets `ENCHANT_EFFECT` (0x04) when the level has an option and writes the three ids after the augment. `EnchantResult` carries the item's options on SUCCESS and SAFE_FAIL, zeros otherwise.
- **Fix on the way:** `apply_paperdoll_change` used to run once per entry in `changed`, and `reequip_at_enchant` lists the item twice (off, then on). An augmented worn item therefore got its options three times after a `//set<slot>`. Each item is now settled once, at its final state, and the worn branch clears before it applies.
- **Not reproduced:** Java can apply an item's options twice at login (once by the restore listener, once by `applyItemSkills`), because each apply is a new `BuffInfo`. Here an option applies once.

**The premium henna slot — done 2026-12-06.** `HennaSlots` holds four dyes, and `Henna` reads `isPremium` and its `<skill>`s. The `PremiumSystem.ini` henna keys are loaded (`EnablePremiumHennaSlot`, `…forNonPremium`, `EnableAnyHennaAtPremiumSlot`).
- **Draw** (`RequestHennaEquip` + `addHenna`): a premium dye needs the slot open (for every account, or a premium one), a second class, and an empty slot 4. Otherwise it gets a bare `ActionFailed`. Slot choice keeps premium dyes in slot 4 and regular dyes in 1-3, unless any-dye is on. A timed dye sets `HennaDuration<slot>`, in Java's `int` arithmetic: the 40320-minute dye 520 overflows to an expiry in the past.
- **Remove** (`removeHenna`, also used for a class change, which in Salvation refunds and charges like a normal removal): the fee is waived for the premium slot of a non-premium account and charged only if the adena is there. Fee and refund are skipped for a timed dye that has run out. The duration variable and the dye skills go.
- **Expiry:** Java schedules `HennaDurationTask` with the absolute time as its delay, which `ThreadPool` clamps to 100 years, so a dye never comes off online. `restoreHenna` (login, class switch) leaves out an expired dye. Java keeps its row; this port's store drops it at the next save.
- **Dye skills:** granted into `OptionSkills` (store = false), so passives pump and actives cast. At enter-world they come before the skill list is re-sent, and on a class switch the outgoing set's skills come off. Java sends no `SkillList` on a draw or removal; neither does the port.
- **Packets:**
  - `HennaInfo` lists slots 1-3 with Java's `3 - getHennaEmptySlots()` count. The premium block follows with seconds left; Java casts to int before dividing.
  - `HennaRemoveList` covers all four slots, max 4 or 3, used = max − empty.
  - `GMHennaInfo` carries the premium slot with its raw duration.
  - `HennaInfo` now goes before `UserInfo`, as Java sends them.
- **Not reproduced:** a dye id `HennaData` does not know is skipped at restore; Java's exception would end the restore there. The flood protector on draw/remove is not ported.

**Appearance stones — done 2026-12-06.** `AppearanceItemData` loads `AppearanceStones.xml` into `GameData.appearance`. Stones whose item does not exist are dropped. A stone with no grade takes every grade except NONE and EVENT; ACCESSORY and ALL also take NONE. Item templates read `isAppearanceable`.
- **State:** an item's appearance is Java's three `ItemVariables`: `visualId`, `visualAppearanceStoneId` and `visualAppearanceLifetime`. It lives on `ItemInstance`/`ItemRow` as `ItemAppearance`. Each flush rewrites those three `item_variables` rows; a zero value is not written. `item_variables` is off the persistence census residue.
- **Flow (`items::appearance`):**
  - The `Appearance` item handler opens `ExChooseShapeShiftingItem`. A second stone gets SM 6084. Beside an enchant request Java's `addRequest` fails quietly but the window still opens; the port does the same. The enchant scroll now also refuses while a shape-shift request is open (Java's `hasItemRequest`).
  - `RequestExTryToPutShapeShiftingTargetItem`, `…EnchantSupportItem`, `RequestExCancelShape_Shifting_Item` and `RequestShapeShiftingItem` follow Java's gate order and messages. `checkConditions` and `findVisualChange` are ported whole.
  - Applying: NORMAL spends the extract, BLESSED keeps it, and the stone and cost are always spent. RESTORE goes through `setVisualId(0)` and so sends the "temporary modification has expired" message. FIXED takes the stone's look or the first matching `<visual>`.
- **Quirks, kept:**
  - NORMAL and BLESSED do not touch the stone variable.
  - A stone with no lifetime leaves an older expiry in place.
  - The extract result packet answers a failed `checkConditions` with the *target* packet's FAILED.
- **Expiry:** a 1 s sweep ends a modification past its time. It drops the variables, sends `UserInfo` and `InventoryUpdate`, and sends SM 4113, or SM 4117 for an enchanted item. A modification that ran out offline is dropped at load without messages (Java's player is not in the world yet).
- **Packets:**
  - The item block sets `VISUAL_ID` (0x08) and writes the id after the enchant options. Its time field shows a timed look's seconds left when the item has no time of its own (`ItemInfo.getTime`).
  - `CharInfo`, `ExUserInfoEquipSlot` and the two shortcut packets apply `getVisualId()`'s race check. The shortcut packets now also write the item's augment options.
  - Char select writes the stored id, and shows a restyled item as its look, as in `restoreVisibleInventory`.
  - An applied stone on a worn item sends `ExUserInfoEquipSlot` for that one slot.
- **Not reproduced:**
  - Item lists write the stored visual id without the race check. Only the 16 stones with race limits (4 `race`, 12 `raceNot`) can differ.
  - The apply's `InventoryUpdate` lists a destroyed NORMAL extract as removed; Java lists it as modified.
  - A warehouse item's modification ends at the next load, not on the minute.
  - The expiry sends the full `UserInfo`, not just its appearance block.
- **Visual armor sets:** the set skills follow Java's listener, which runs twice per worn item. The first pass goes by item id. The second, when the item's look comes from a FIXED stone (`getStone(stoneId > 0 ? stoneId : visualId)`), goes by visual id and counts every worn item by its own `getVisualId()`. The set's enchant floor is read by item id in both passes. Java never reads `visual="true"`, so the port's skips of visual sets are gone: wearing the real pieces (Metal Suit, Ninja, Special Ops) completes those sets too. A FIXED look applied to or ending on a worn item re-derives the sets.
  - **Not reproduced:** Java's `applyVisualSetSkills` grants every level of the set's skills once the set minimum is met, ignoring the per-skill piece counts, until the next equip settles them. Here the levels match the pieces worn.
- **Found on the way:** 11 of the 13 `char_persistence` tests fail in the baseline. b8458176f made the DB thread send `CharactersLoaded` before `CharacterCreated`, and those tests still expect the old order. The new `item_appearance_persists` follows the current order.

### S11 — Remove the deviations (2 days) — done 2026-12-06
Per D8, nothing from [CUSTOM_DIST_DEVIATIONS.md](CUSTOM_DIST_DEVIATIONS.md)
carries over. Remove each Rust-side behaviour together with its tests, and
restore Salvation's data where the dist was edited:
- Cruma Tower 3rd-floor coordinate.
- Advanced HQ half-damage fix: Salvation's behaviour, bug included.
- `StrictDelevelSkillRemoval`: the config side is done in S1, and only the
  `strict` parameter remains.
- Over-enchant accessory ceiling.
- `HtmCache` override.
- Shadow Weapon coupon buttons and the Formal Wear (Q33–Q37) levels: take
  Salvation's as shipped.
- Drop Q214 and the TvT thaw entries, and close CUSTOM_DIST_DEVIATIONS.md with a
  pointer to `interlude`.

**Outcome:**
- **Cruma Tower:** the dist already ships Salvation's two-floor entrance list; the deviation's tests are removed.
- **Advanced HQ:** Salvation still has the 1.5× bug. Under the to-fix rule (2026-12-06) the halving stays as fix F16 rather than a deviation.
- **`StrictDelevelSkillRemoval`:** the parameter was already gone; a stale doc mention is fixed.
- **Over-enchant:** Salvation fixed this itself: a missing accessory ceiling takes the armour one, then all three ceilings get +1 (30 on this dist). The port does the same. The zero-means-absent `Option` is gone, and so is the case-insensitive name match (Java's is case-sensitive). Also ported: `UseItem`'s check on the clicked item, and the two chat lines and 6 s banner before the punishment. Test worlds use `EnchantData::for_test()`, which carries the dist's ceilings.
- **`HtmCache`:** the dist ships Salvation's `False`, the Java default `true` is the port's default, and the lazy branch is implemented.
- **Shadow Weapons:** the pages are Salvation's as shipped. Their D-grade button is dead in Java; fixed as F17.
- **Formal Wear (Q33–Q37), Q214:** not in Salvation's dist; nothing to remove.
- **TvT thaw:** Salvation's `EndFight` already thaws the servitor; the port matches, and only the comments changed.
- **Level-up refill:** the port refilled HP/MP on level-up; it now refills CP only.
- CUSTOM_DIST_DEVIATIONS.md is closed with a pointer to `interlude`.

**Baseline cleanup (from 2026-12-06):** every milestone is meant to end green, and 66 tests still failed. Each failure is either a test pinning Interlude data, or a gap.
- **Clan halls (21):** the tests pinned Interlude's 48 halls and Onyx Hall's terms; they now use Salvation's (57 halls, 100M bid, 40M lease). Found F18.
- **Community board (8):**
  - The `_bbs_buff_scheme_*` commands were Interlude's `HomeBoard`; Salvation has none, so they are removed with their tests.
  - `CommunityPremiumSystem` defaulted on; Java's default is off.
  - The multisell tests use Salvation's 600026 and 1235 entries.
- **Admin (5):**
  - `//getbuffs` is Salvation's `showBuffs`: rows grouped by skill with icon and toggle marker, 7 per page, `getbuff_skills.htm`, and `THAT_IS_AN_INCORRECT_TARGET` with nothing selected (no self fallback).
  - New `//viewskilleffects[_ps]` (`getbuff_effects.htm`) lists one row per `<effects>` name, which `Skill.effect_names` now keeps. Java's `isInUse` red marking is not modelled (the port refuses a lower stacked buff rather than suspending it).
  - The punishment console reads `admin/punishments/`.
  - The level-cap tests use Salvation's 110 (`MaximumPlayerLevel`).
- **Scripts (6):**
  - The castle blacksmith and mercenary pages use Salvation's `bypass Script <name>` verb.
  - ToIVortex lives in `ai/areas/TowerOfInsolence/` (same tables).
  - The exchange-window tests use Pinter's unsealing list (311262506); Salvation's Mammon list 31126001 is a crafting list.
  - The DayNightSpawns census uses Salvation's counts. Found F20.
- **Tutorial:** Interlude's Q255 tutorial, NewbieGuide and NpcLocationInfo are removed. Salvation's `ai/others/Tutorial` replaces them: the window opens 26 s after login, and `chat_window` finishes it. The tutorial-window packets now run Salvation's handlers (`admin_`, `TutorialClose`, `Script`), and only a bypass press fires `ON_PLAYER_BYPASS`. Found F21.
- **Script inventory:** every script's Java path was checked against Salvation's tree.
  - Removed (Interlude only): Toma's wandering spawn (Salvation spawns him statically), Pytan, Cave Maiden, and Dr. Chaos with the Gigantic Chaos Golem (his NPC stands with the default page).
  - Mammons: Salvation's single `ai/others/Mammons` script replaces Interlude's three. The Blacksmith (31126), Merchant (33739) and Priest (33511) move together every hour to Aden, Giran or Rune. The Blacksmith says a random line, and `AnnounceMammonSpawn` names his town.
  - FeedableBeasts is replaced by Salvation's `ai/areas/BeastFarm`: the four alpine species, spice skills 9049–9054, and Freya tamed beasts that take the owner's name as title and eat one spice a minute from the owner's bag. The non-Freya tamed-beast code (template buffs, 20-minute clock, mad cows) is gone, since nothing on Salvation spawns it. `onSkillSee` now receives the skill's targets. Found F22 and F23.
  - Salvation's `ai/areas/DragonValley` scripts are ported (`area_monsters.rs`, `area_npcs.rs`).
- **Data tests (6):**
  - The character-create test reads the reloaded list before the insert reply.
  - The noble tree has 21 entries.
  - The siege-guard ticket pays the list's 20% `baseTax`.
  - Angelina's Giran spawn is at z -3480.
  - Confuse is carried by 1105 and 1213 only. Curse Discord (1163) is a `Distrust` skill (ported below).
  - The Valakas Meteor Storm scope is `VALAKAS_SCOPE`. Under the old name it parsed as single-target and could hit Valakas himself.
- **`Link` bypass:** this was a real gap. The whitelist was Interlude's; it is now Salvation's 57 pages, and a `teleporter/` page needs a teleporter targeted (Java's "precaution"). The `RequestLinkHtml` and bypass-casing tests use Salvation pages: Galladucci's `multisell 300974001`, and the Happy Hours `Multisell 34262xx` buttons for the capitalised verb.
- **Armour condition:** this was a real gap. `ConditionUsingItemType` is now Salvation's form:
  - A chest counts only with matching legs, or as full armour. A chest over bare or mismatched legs reads as NONE.
  - Legs with no chest fall through to the worn mask, with an untyped left-hand armour treated as a SHIELD.
  - Outside a full robe, Spellcraft's −50% branch now applies (floored at ×0.7).
- **Stat tests:** the mystic stat tests use Salvation's WIT/CHA bonuses and Apprentice's Wand (cast speed 599, attack speed 392). The wyvern success page, ClanMaster's 9000-04 gate (Salvation has no 9000-03) and the territory residence skills (castles grant none) are updated too.
- **Gap:** the NPC finalized-stats parity test (Interlude's Stakato 22109, which Salvation lacks) is removed. Re-derive it on a Salvation monster against the Java server with the parity recorder.
- **Gap:** Salvation's custom SchemeBuffer NPC (Thiago, 50008, `type="SchemeBuffer"`, no spawn) has no port. Its `buffer_schemes` boot load and the store/delete DB commands stay for it.

### S12 — Content (open-ended)
**Quests are in scope (user, 2026-12-08).** They had been deferred since
2026-10-28 while mechanics and config parity were settled; the class-change
quests were the only exception.

**Quest scope.** Salvation's Java has 557 quest scripts in `scripts/quests/`.
Out of scope: its `not_done/` folder (26 unfinished scripts) and the 105 quests
`MissingQuests.txt` lists as never written. The port has 40 today:
- the 12 class-change quests (S8: 10331, 10360, 10341–10346, 10338,
  10751–10753), already ported from Salvation's Java;
- 28 quests that also existed in Interlude. Their Rust ports were written
  against Interlude's Java and must be re-checked against Salvation's.

Same rules as the mechanics: Java parity, Java bugs on the F-list and fixed,
tests for each quest. Quest work is interleaved with the remaining mechanics
slices (the S7 gaps, Raina and dual class, the ability tree, fortresses), not
held until they are done.

The first quest slice is a **quest census** in `crates/tools/tests`, alongside
`coverage_census`. It lists Salvation's quest scripts, the port's registered
script ids, and the difference, grouped by level band, so the gap is counted,
not hand-kept. The second is the 28 re-checks.

**Quest census — done 2026-12-08.** `crates/tools/tests/quest_census.rs`.
- It counts the `Q<id>_<Name>/` folders with a Java script (557; `QuestMasterHandler.java` sits beside them and is not one) against the quest ids `scripts::build_registry` registers (40), and fails when either moves, or when the port registers a quest Salvation does not have.
- `INTERLUDE_ERA` listed the 28 ports still to re-check against Salvation's Java; it went with the last re-check.
- `dump_quests_tsv` (ignored) writes `target/quests.tsv`: id, name, start level, band and status (todo, done), ordered by level. The start level is read off `addCondMinLevel`/`addCondLevel`, a `getLevel()` check or a `MIN_LEVEL` constant; 20 quests have none it can read.
- Done / total by start level, 2026-12-08 (re-checks not counted as done):

  | Band | Done | Total |
  |---|---|---|
  | 1–19 | 1 | 21 |
  | 20–39 | 2 | 28 |
  | 40–59 | 0 | 57 |
  | 60–75 | 0 | 63 |
  | 76–84 | 7 | 94 |
  | 85–99 | 2 | 195 |
  | 100+ | 0 | 79 |
  | unknown | 0 | 20 |

**Quest re-checks, batch 1 (32–37, 42–44) — done 2026-12-08.** Each port compared line by line with Salvation's Java, not with the Interlude-to-Salvation diff: several ports had been "restored to authentic Interlude" on purpose and differed from both.
- **An Obvious Lie (32):** Gentler's last materials are 70 Armor Fragments and 145 Gems (were Thread and Suede). Maximilian's under-level page is `30120-03.htm`. Kill credit goes to a random cond-3 party member near the Alligator (the killer weighted 3×), and reaching 20 herbs sets cond 4 without a second sound.
- **The Formal Wear chain (33–37)** is Salvation's level-85 version: Salvation's materials (Leather, Thread, Armor Fragments, Accessory Gems, Iron Ore, Cokes), Corpse and Explosive Spiders for the Spinnerets, no gate on Make Formal Wear, Jeremy no longer takes the Signet Ring, and Woodley wants 500,000 Adena on hand at cond 3. The kill hooks credit a random party member on the right cond.
- **Help the Uncle/Sister/Son (42–44)** already matched apart from F60.
- F57–F60 fixed.
- The census's `INTERLUDE_ERA` is down to 19.

**Quest re-checks, batch 2 (Primeval Isle: 109–111, 124–126, 641–643, 688) — done 2026-12-08.**
- **In Search of the Nest (109)** was the Interlude version: now level 81 with Salvation's pages (`31553-01…07`), its 900,990 Adena / 8.55M XP reward, and its own level gate page; F61.
- **To the Primeval Isle (110)**: F62.
- **Elrokian Hunter's Proof (111), Attack Sailren (641), A Powerful Primeval Creature (642), Rise and Fall of the Elroki Tribe (643), Defeat the Elrokian Raiders (688):** kill credit now goes to a party member, as Java picks (they were killer-only). 642 also opens its navigation pages again (`32105-03/04/10/12`), which the port had dropped; 643 has F66.
- **Meeting the Elroki (124)** already matched.
- **The Name of Evil 1/2 (125, 126):** F63–F65. 126's Weapon Enchant is a plain `giveItems`, no longer scaled by the reward rate.
- 110 and 111 show `noquestlevelreward.html` when the player has dropped below the level by the time of the reward (new `QuestCtx::no_quest_level_reward_html`).
- The test helper `decode_any_html` read any extended packet as a page; it now takes only `NpcHtmlMessage` and `ExNpcQuestHtmlMessage`.
- F61–F66 fixed. `INTERLUDE_ERA` is down to 9: 210, 344, 420, 421, 617, 620, 622, 623, 662.

**Quest re-checks, batch 3 (210, 344, 420, 421, 617, 620, 622, 623, 662) — done 2026-12-08.** The re-checks are finished: all 40 ported quests follow Salvation's Java.
- **Obtain a Wolf Pet (210):** steps advance quietly (`setCond(n)`), a step that doesn't apply shows nothing, and the level gate is the start condition.
- **1000 Years, the End of Lamentation (344):** Salvation's level window, 48–55, with its `nolevel.html` (the port had Interlude's 52 cap).
- **Little Wing (420):** Salvation's materials (Accessory Gems, Armor Fragments, Cokes) and stone breakers (the Nymphs, seeds and Apherus); a Fairy Dust reward is one Dragonflute (the port gave two); F69.
- **Little Wing's Big Adventure (421):** the trees speak their `NpcStringId`s; F70. Salvation ships the hatchling and strider pets, so the old "dist-data gap" note is gone.
- **A Game of Cards (662):** Salvation's 31 gem monsters, gems and prizes by plain `giveItems`, and Java's own party pick (the killer twice, plus members holding the quest); F71.
- **Four Goblets (620):** F72–F74. **Gather the Flames (617):** F67. **Specialty Liquor Delivery (622):** F68.
- Party kill credit replaces the killer-only kills in 344, 420, 617, 623 and 662.
- New `QuestCtx::retarget` and `QuestCtx::party_members`, for scripts that pick a party member their own way.
- Census by start level, done / total: 1–19 2/21, 20–39 6/28, 40–59 3/57, 60–75 11/63, 76–84 11/94, 85–99 7/195, 100+ 0/79, unknown 0/20. Next: new quests by band, interleaved with the mechanics slices.

**New quests, batch 4 (Talking Island 1: 10320, 10321, 10541–10544) — done 2026-12-08.** The newbie chain runs 10320 → 10321 → 10541 → 10542 → 10543 → 10544 → 10330 → 10362 → 10363 → 10364 → 10365 → 10366 → 10331; this batch is its first six. All six sit in the census's "unknown" band: their start conditions give a maximum level only.
- **10320:** Pantheon to Theodore. A new non-Ertheia character is flagged `TI_presentation_movie`; the first walk into the square's zone (200034) plays the island presentation. New: `NewCharacter.variables`, the `character_variables` rows an `ON_PLAYER_CREATE` listener writes, inserted with the character.
- **10541:** the Training Dummies, the Adventurers' Guide's buffs, the dummies again; F75.
- **10542** and the **Museum Dungeon** (instance 182): shots, the museum, Toyron, the book desk, two thieves that only skills hurt; F76, F77. New engine hooks: `QuestScript::on_instance_enter` (Java `InstanceScript.onEnter`, called for each member on entry, `first_enter` for a fresh instance), and `on_damage_received` / `damage_received_npcs` (`ON_CREATURE_DAMAGE_RECEIVED` and `ON_CREATURE_ATTACKED` on an NPC; a `DamageReturn` overrides the damage, Java's `terminate` as 0).
- **10543** (F78) and **10544** (F79): Wilford's weapons; the four supply boxes and the race master's reward, the master's pages naming him (`%name%`).
- **Pantheon** and **Toyron** AIs (their pages, the museum teleports, Pantheon's line every 10 s). Talking Island's other area AIs (Shannon's and Theodore's lines, the training soldiers, the golems, …) are flavor and wait for a Talking Island area slice.
- New `QuestCtx` helpers: `npc_name`, `set_npc_var_int_of`, `send_npc_log` / `send_npc_log_list`, `npc_set_invul`, `npc_max_hp`, `player_target`.
- Gaps: a plain hit on a museum thief is a hit for 0 rather than no hit; the Spoil check matches the skill id only.
- Census: 46 ported; the "unknown" band is at 6/20.

**New quests, batch 5 (Talking Island 2: 10330, 10362–10366) — done 2026-12-08.** The newbie chain is complete up to the already-ported 10331.
- **10330:** the race's master, Mila, Lakcis; F80. **10362:** ten Stalkers and ten Crawlers; F81. **10363–10365:** the drops of exploration areas 2–4 (`giveItemRandomly`). **10366:** forty husks.
- **Ye Sagira teleport devices** (`ai/areas/TalkingIsland/YeSegiraTeleportDevice`, 14 devices): the village, the observatory, the exits and the five exploration areas, landing within the teleport offset (new `QuestCtx::teleport_scattered`). A new non-Ertheia character is flagged `TI_YESEGIRA_MOVIE`; their first trip to the observatory plays the ruins' movie. Character creation now collects every `ON_PLAYER_CREATE` listener's variables. Java's `TELEPORT_TO_NEXT_STAGE` event to 10365, which 10365 does not handle, is left out.
- Census: 52 ported. By start level: 1–19 8/21, 20–39 6/28, unknown 6/20, the rest unchanged.

**New quests, batch 6 (Ertheia 1: 10732–10739) — done 2026-12-08.** Ertheia's newbie chain runs 10732 → 10733 → 10734 → 10735 (wizard) / 10736 (fighter) → 10737 → 10738 → 10739 → 10740…; this batch is its first eight.
- **10732:** Navari to Gereth (`ExShowUsm` 14). **10733:** Gereth's recommendation through Dia to Katalin (fighter) or Ayanthe (wizard); F85.
- **10734:** the Training Dummy, the Adventurers' Guide Apprentice's buffs, the dummy again; a wizard runs conds 1, 2, 4, 6, 7, a fighter 1, 3, 5, 6, 8; F82, F83, F86.
- **10735 / 10736** (one script, two quests) and the **Faeron Training Grounds** (instances 251, 252, one script, two copies): two Floatos, shots, two more Floatos, two Ratels, two kills a stage counted in memo-state-ex 0 with the NPC log; a skill hit on a Ratel takes half its HP more; F84.
- **10737:** the support box to Grakon for an Apprentice Adventurer's staff or fists; F82. **10738:** Grakon's note to Evna; F85. **10739:** Evna's four supply boxes through Denya, Pelu and Ceri to Sivanthe's armor and jewelry; F85.
- The quest window now drops a quest whose start-condition page is empty (a race or class gate) instead of listing it red, as Java's `ScriptLink` does. Katalin's list for an Ertheia wizard showed Q10736 red until then.
- Gap: the Ratel's extra half-HP hit is untested.
- Census: 60 ported. By start level: 1–19 13/21, 20–39 7/28, unknown 8/20, the rest unchanged.

**New quests, batch 7 (Ertheia 2: 10740–10746) — done 2026-12-08.** Ertheia's newbie chain is complete up to Gludin (10746 ends at Levian).
- **10740:** twenty relics to the **Remembrance Tower** (`ai/areas/FaeronVillage/RemembranceTower`: its page, and the `action` event that lights its emitter for 3 s). **10741:** honey and meat; F85. **10743:** every third Growler a player kills brings out an Evolved Growler on them. **10744:** Treant and Leafie leaves. **10746:** Astiel's trip to Gludin and Levian's equipment set.
- **10742:** Ricky. The start Ricky runs Leira's `ricky_quest` route and leaves at its end; the right one of the three Kiku's Caves (each with its own `caveId` spawn parameter) brings out a Ricky who follows the player, checked every 2.5 s, to Leira; the wrong one a Kiku; F89.
- **10745** and **Karaphon Habitat** (instance 253): entry needs Q10745 at cond 1 and no re-entry penalty; the Karaphon's death sets the 12 h 45 min penalty; Dolkin's double appears 5 s after the third kill; F87, F88.
- **Instance re-entry penalties** (Java `InstanceManager._playerTimes` and `character_instance_time`): restored at boot, written `INSERT IGNORE` by `Instance.setReenterTime()` with SM 2720, dropped (row deleted) once passed. The `Quest` (SM 2098) and `Reenter` (SM 2100) entry conditions; `<reenter><reset>` parsed, with `calculateReenterTime` (a fixed delay, or the earliest weekly/daily time, in UTC as the siege schedule is). `/instancezone` (`ExInzoneWaiting`) and `//instancezone` list the running penalties; `//instancezone_clear` deletes one. Not ported: the automatic `ON_ENTER`/`ON_FINISH` stamps of the ten templates that declare them, none of which has a ported script yet. New `SmParam::InstanceName` (type 10).
- Other engine additions: an `<npc>` spawn line's own `<parameters>` (`NpcSpawnDef.parameters`) and `QuestCtx::npc_param_int` (Java `npc.getParameters()`, the line's over the template's); `QuestScript::on_route_finished` / `route_finished_npcs` (`ON_NPC_MOVE_ROUTE_FINISHED`, fired by the walker at a non-repeating route's end); a quest `add_spawn` attaches a walking route when it lands on a route's spawn point, as Java's `WalkingManager.onSpawn` does for every spawn; `QuestCtx::notify_script_event` (`ScriptManager.getScript(name).notifyEvent`), `npc_broadcast_event_trigger` (`OnEventTrigger`), `instance_set_reenter_time`.
- Census: 67 ported. By start level: 1–19 20/21, the rest unchanged.

**New quests, batch 8 (the Sakum line: 10332–10337) — done 2026-12-15.** R16 begins: the band 1–19 is complete, and 20–39 is under way.
- **10332:** Kakai to Bathis. The first walk into zone 12016 after Start of Fate, by a player at level 20–40 without the quest, plays `SI_ILLUSION_04_QUE` (107) once (`Q10332_MOVIE`, cleared when the quest ends); 11 s later, while the player still has no quest state, "Pa'agrio Lord Kakai is calling for you."
- **10333:** Bathis, Vent, and Schunain at Windmill Hill: seven Lizardmen, five Vaku Orcs, and five badges (one in two spider kills). **10334:** Schunain's report to Bathis.
- **10335:** Kallesin's hunt in the Ruins of Agony; a Zombie Leader counts as a Ruin Zombie. **10336:** Kanilov, then Zenath's Sakum's Sketch for the Adventurers' Guildsman. **10337:** Silvan's hunt; Java's empty start pages hide the quest from Ertheia and from players outside levels 28–40, and the bat counter shows under id 27458, as Java logs it.
- No Java bugs in this batch.
- Census: 73 ported. By start level: 1–19 21/21, 20–39 12/28.

**New quests, batch 9 (Ertheia 20–39: 10755–10764) — done 2026-12-15.** Ertheia's levels 20–39 are complete.
- **`LetterQuest`** (`scripts/quests/letter_quest.rs`), the base class of 24 Salvation quests. A letter quest has no start NPC. A qualifying player gets a tutorial question mark at login and on level-up (not with `DisableTutorial`, not for `ALLOWED_BALTHUS_CLASSES`). Clicking it starts the quest, plays the sender's voice line, gives the start scroll and shows `popup.html`, whose button teleports the player (behind 10751's tutorial-teleport refusals) and takes the scroll. At cond 1, any bypass moves the quest to cond 2, as Java's listener does. Abandoning the quest restarts it with SM 4091. **10755** (Windy Hill) and **10760** (Orc Barracks) are the first two subclasses.
- **10756–10758:** Pio's Windy Hill line. Thirty Unworldly Winds; five Wind Vortexes and a Giant or Immense Windima; the summoned Windima (F167).
- **10761–10764:** Vorbos's line. Thirty Turek Orcs; the Marionette's key (70%); Chertuba's key; ten chained spirits freed for Loosened Chains.
- Engine: `QuestScript::on_quest_aborted` (Java `onQuestAborted`, called by `RequestQuestAbort`); `QuestCtx::tutorial_show_html`. **`deleteMe` now runs `onDecay`:** `delete_npc` used to only despawn. Like Java, it now goes through `Spawn.decreaseCount`, so a spawn-list NPC a script removes comes back after its respawn time instead of staying gone until restart (`npc::on_decay`, split out of `handle_npc_decay`).
- Census: 82 ported. By start level: 1–19 21/21, 20–39 21/28.

**New quests, batch 10 (the rest of 20–39: 10358, 10359, 137–141) — done 2026-12-15.** Levels 1–39 are complete.
- **10358:** Lef's Divided Sakum, Poslof, the last of the Sakum line (F168). **10359:** Traces of Evil, the Guildsman and Fred, then one of eight masters by race and class; Java's eight race switches are kept as one table.
- **137, 138:** Sylvain's Temple Champion. 137 waits for 134 and 135 (level 41, not yet ported). **139–141:** Shadow Fox: Mia, Kluck and Xenovia, Natools (F169, F170).
- Census: 89 ported. By start level: 1–19 21/21, 20–39 28/28.

**New quests, batch 11 (40–41: 10390–10392, 10460, 744, 10769, 10770, 134, 135) — done 2026-12-15.**
- **10390:** Kekropus' Letter, from the player's own class master (by race and fighter or mage; the NPC's template race), with Bathis's tutorial-window letter and an Alligator Island hint from the invisible watchers (`onCreatureSee`) (F171). **10391, 10392:** Eli, Chel and Iason. **10460, 744:** Enron's leather hunts; 744 repeats (F172).
- **10769:** the third `LetterQuest` (Sylvain, Lorain). **10770:** Lorain's grail hunt for Janssen.
- **134, 135:** Temple Missionary and Executor, whose badges unlock 137 (F169, F170). Their real start level is 35; the census reads 41 off `MAX_REWARD_LEVEL`.
- Engine: `QuestCtx::give_item_randomly_range`, Java's `giveItemRandomly(…, minAmount, maxAmount, …)`; the single-amount form now calls it.
- Census: 98 ported; 40–59 12/57.

**New quests, batch 12 (44–46: 10393–10395, 10771, 10772, 10774–10777) — done 2026-12-15.**
- **10393:** Kekropus's second letter, the first non-Ertheia `LetterQuest` (Fluter in Oren, Kelios in the Outlaw Forest, the watchers' hunting tip). **10394, 10395:** Kelios's three hunts; Leo's fifty Oel Mahums.
- **10771:** Janssen's fragments ground in Cruma Tower's hidden crushers (F173); a crusher removed by the script respawns through batch 9's `onDecay`. **10772, 10777:** the magic owl reports. **10774:** the fourth Ertheia letter. **10775:** Rombel's forty energies. **10776:** Narsides woken at the destroyed device, his minions and his enraged form (F174).
- Census: 107 ported; 40–59 21/57.

**New quests, batch 13 (40–42: 183–191, the Cruma Tower alarm) — done 2026-12-16.**
- **183:** Kusto, Lorain and Nikola, whose reward page offers **184** (the contract) or **185** (the consideration) (F175). The two are one copy in `nikola_contract.rs`; the destroyed device sets off the Giant's alarm (`cruma_alarm.rs`, `ai/areas/CrumaTower/Alarm`), whose passcode gives the metallograph and Lorain's certificate, or whose two-minute countdown crushes the recorder.
- **186 → 189:** the certificate, the Leto Lizardman accessory for Luka, then Luka's scroll of decoding. **187 → 190:** the metallograph for Nikola and Kusto, then Juris's lost dream. **188 → 191:** the broken pieces for Dorothy, then her repaired metallograph. All starts check their offers (F176).
- Census: 116 ported; 40–59 30/57.

**New quests, batch 14 (46–52: 745, 10397–10399, 10707, 10708, 10779–10781) — done 2026-12-16.**
- **745:** Fluter's subclass hunt for Kelios and Mouen (F177). **10707:** Leo's warning fires and their vengeful spirits (F178).
- **10397, 10779:** Kekropus's and Navari's letters to Andy in the Sea of Spores (`LetterQuest`). **10398 → 10399 → 10708:** Andy's badges, Bacon's alphabet tablets and the Barrier Enforcer key (F178). **10780 → 10781:** the Ertheia side, eighty kills and eighty wind spirit fragments. Their starts check their offers (F176).
- 10709 waits for 10403 (level 58), its prerequisite.
- Census: 125 ported; 40–59 39/57.

**New quests, batch 15 (56–58: 747, 10401–10403, 10709, 10782–10784) — done 2026-12-16.**
- **10401, 10782:** Kekropus's and Navari's letters to the Forsaken Plains (`LetterQuest`). **10402 → 10403 → 10709:** Eblune's hundred kills, Novian's Guardian Giant Akum, and Akum's memory at the control device (F178). **10783 → 10784:** the Ertheia side, the embryo predators' scraps (F179) and the broken device. **747:** Paterson's repeatable main-class hunt (F172 as in 744). Their starts check their offers (F176).
- Engine: `QuestCtx::npc_attack_player_desire`, Java's `addAttackPlayerDesire` — 999 hate, then the attack order. The port's quests used `npc_attack_desire`, which orders only a friendly NPC, so the monsters they called up (10707, 10708, 10758, 10771, 10776, the Museum Dungeon thief) ran but never attacked; they use the new call now.
- Census: 133 ported; 40–59 47/57.

**New quests, batch 16 (48–59: 10353, 482, 483, 136, 371) — done 2026-12-17.**
- **10353, 482, 483:** the Krasis in the Tower of Insolence — Rieyi's certification, its daily repeat, Ende's daily blood hunt (F180, F181). **Gap:** none of their NPCs (Rieyi 33155 and 33406, Kyuori 33358, Ende 33357) spawn anywhere in Salvation's data, so the three run only where a GM places them; Rieyi's buff and teleport buttons in 10353 name a `Rieye` script that does not exist.
- **136:** Hardin's ectoplasm, crystals and seal, for a transformation book (F183). **371:** Reva's urns and Patrin's porcelain appraisal, repeatable (F182).
- Engine: `QuestCtx::npc_trigger_cast(target, …)`, Java's `SkillCaster.triggerCast` on any target; the player-only form calls it.
- Census: 138 ported; 40–59 52/57.

**New quests, batch 17 (53: 115, 648) — done 2026-12-17.**
- **115:** Rafforty, Misa's letter, the four ice sculptures and Kier's report (F184); the sculptures' four copies of the same rules are one rule by bit. **648:** Rafforty's ice crystals and hemocytes, and the ice shelf's guessing game; repeatable (F185).
- Census: 140 ported; 40–59 54/57.

**New quests, batch 18 (386, 663) — done 2026-12-17.**
- **386:** Romp's bingo for stolen Infernium ore (F186); the Crimson Drake's 2.1% ore chance is Java's in every chronicle and is kept. **663:** Wilbert's sun-and-moon cards for spirit beads (F187).
- Census: 142 ported; 40–59 56/57 (128, the Pailaka instance quest, is left).

**New quests, batch 19 (60: 15, 470, 474, 618, 627) — done 2026-12-17.**
- **15:** Vladimir's errand to the necromancer and the Hierarch. **470, 474:** the Adventurers' Guide's 60–64 dailies, Agripel's ashes and Vishotsky's meat. **618:** Klein's vacualite (F188). **627:** the necromancer's beads, seal and gem (F189). F176 on all five start buttons.
- Census: 147 ported; 60–75 5/57.

**New quests, batch 20 (61: 10404–10406, 10710, 10785–10787) — done 2026-12-17.**
- **10404, 10785:** Kekropus's and Navari's letters to Shuvann in the Fields of Massacre (letter templates). **10405, 10406, 10710:** the seeds, the flowers and the repository with its five embryos (F190). **10786, 10787:** the Ertheia line, 150 kills and the suspicious boxes (F191); `QuestCtx::npcs_near` ports `getVisibleObjectsInRange` for the box's purifiers. F176 on the five start buttons.
- Census: 154 ported; 60–75 12/57.

**New quests, batch 21 (61–62: 17, 16, 748) — done 2026-12-17.**
- **17, 16:** the Hierarch's altar rounds after 15, four saints' altars then five evil ones; each quest writes the altar step once, by the altar's place in the round, where Java writes it per altar (F192). **748:** Paterson's repeatable 200 Slaughterer's Marks, paid by Mathias (F193).
- Census: 157 ported; 60–75 15/57.

**New quests, batch 22 (65: 10408–10413) — done 2026-12-17.**
- **10408–10410:** Kekropus's letter to Dokara in the Swamp of Screams, the wounded vagabond, and 300 embryos that rise from the stakato a player on the quest kills — fighters only. **10411–10413:** the same through Hatuba in the Forest of the Dead, for mages. `Letter` gains `mage` for Java's `canShowTutorialMark`, which these two letters override (every earlier letter keeps the base `true`). F176 on the four start buttons; no other Java bugs.
- Census: 163 ported; 60–75 21/57.

**New quests, batch 23 (65: 10789–10794) — done 2026-12-17.**
- **10789, 10792:** Navari's letters to Dokara (fighters) and Hatuba (mages), from Innocentin in Rune — letter templates with `mage`. **10790, 10791:** the Marauder's 300 stakatos, then five Suspicious Cocoons whose last calls up the Needle Stakato Captain, with Kain van Halter as an invulnerable friendly NPC fighting it. **10793, 10794:** the Cloud Breaker's 200 undead, then 100 near the Cursed Village and the Tombstone's Old Jewelry Box. F194; F176 on the four start buttons.
- Census: 169 ported; 60–75 27/57.

**New quests, batch 24 (70: 10414–10417, 10795–10797) — done 2026-12-17.**
- **10414, 10415:** Kekropus's letters to Janitt at the Wall of Argos through Andrei in Goddard, fighters and mages. **10416, 10417:** 200 beasts of the valley and the Eye of Argos, then Daimon the White-Eyed and the Eye's message back to Janitt (F195). **10795–10797:** the Ertheia line through Gregory and the Hermit: 200 beasts, then 100 more and Daimon. F176 on the four start buttons.
- Census: 176 ported; 60–75 34/57.

**New quests, batch 25 (65–70: 31, 476, 485, 621, 761, 762, 763) — done 2026-12-17.**
- **476, 485:** the Adventurer's dailies for Andrei (four beasts of the Garden of Beasts) and Walderal (Hot Springs water). **761, 762:** Pierce's and the Mysterious Wizard's dailies, fighters and mages, paid by the talon or blood count (F196 for 762). **763:** Andrei's repeatable Malice-and-Eye hunt at the Wall of Argos (F196). **31:** Abercrombie's journal and the four Forgotten Monuments. **621:** Jeremy's egg round. `QuestCtx::already_completed_daily_html` ports `getAlreadyCompletedMsg(player, DAILY)`. F176 on the seven start buttons.
- Census: 183 ported; 60–75 41/57.

**New quests, batch 26 (74–75: 13, 119, 488, 489, 10273, 10274) — done 2026-12-17.**
- **13:** Fundin's parcel to Vulcan. **119:** the Nameless Spirit's lullaby, for holders of the Antique Brooch (F197). **488, 489:** the Adventurer's dailies for Dolphren and Bestian (F197 for 488). **10273, 10274:** Lekon's falcon-or-owl Vulture Rider hunt (F197), then the Star Stone scrolls, whose skill breaks the stone (`onSkillSee`). F176 on the six start buttons; 13's and 10274's also gave their items on every press.
- Census: 189 ported; 60–75 47/57.

**New quests, batch 27 (75: 551, 553) — done 2026-12-17.**
- **551, 553:** the Grand Olympiad Manager's dailies for nobles: ten matches fought, and ten won in a row. `QuestScript::on_olympiad_match_result` ports `addOlympiadMatchFinishId`, fired beside the clan-mission hook wherever the Olympiad raises `ON_OLYMPIAD_MATCH_RESULT`; `QuestCtx::is_noble`. 551's `onOlympiadLose` is never raised in Java and is not ported. F176 on both start buttons, which also restarted the quest when pressed again.
- **10369** (Noblesse Soul Testing) was deferred, and came 2026-12-19 with EvasHiddenSpace: at cond 14 Cerenas sends the player into that instance, and the quest cannot be finished without it. The 60–75 band's other two, 129 and 144, wait on their Pailaka instances.
- Census: 191 ported; 60–75 49/57.

**New quests, batch 28 (76: 10419–10422, 10424–10427) — done 2026-12-17.**
- **10419, 10424:** Kekropus' letters, fighters to Hansen at the Varka Silenos Barracks and mages to Lugonnes at the Ketra Orc Outpost, generated from 10414.
- **10420, 10425:** a hundred each of Embryo's backup shooters and wizards; every Varka or Ketra killed calls one up until that hundred is in. 10425 is the Varka script with Ketra's ids, Lugonnes' pages, the wizard group and a level cap of 80.
- **10421, 10426:** the commanders, paid in fifteen of the attribute stone the player picks (`reward_<id>`, one helper for all four assassinations). **10422, 10427:** the chiefs, with Kampf turning up for a minute (F198 for 10427). F176 on the eight start buttons.
- Census: 199 ported; 76–84 19/94.

**New quests, batch 29 (76: 10521–10528) — done 2026-12-17.**
- **10521, 10525:** Queen Navari's letters to the same fronts, for Rippers (Varka) and Stratomancers (Ketra). Their `canShowTutorialMark` names one class, so the letter's mage/fighter flag became `letter_quest::Mark`, which adds `Mark::Class`.
- **10522, 10526:** the Ertheia Embryo hunts, a hundred of each; unlike 10420 and 10425, every Varka or Ketra killed still calls an embryo after the count is full, as written.
- **10523, 10527:** the commanders (F199 for 10527). **10524, 10528:** the chiefs, who call Kampf or Belos as they fall. The Ertheia versions pay exp only, with no attribute stone. F176 on the six start buttons.
- Census: 207 ported; 76–84 27/94.

**New quests, batch 30 (76: 10370–10372, 491) — done 2026-12-17.**
- **10370–10372:** the master of the player's race sends a fourth-class player to Andrei and Gerkenshtein: Remnant Ashes, then the succubus count (a party member may take the kill, `retarget_random_party_member`), then Succubus Essences for the report Andrei pays for in an attribute stone. **491:** Sirik's daily for the awakened, fifty Dimensional Fragments paid by level. F176 on the start buttons; F200.
- **10800** waits for 10799 (level 81), which it requires; its reward bypass, like 10372's, names any item id, to be fixed when it is ported.
- Census: 211 ported; 76–84 31/94.

**New quests, batch 31 (76: 61, 764, 765, 901) — done 2026-12-18.**
- **61:** the Kamael Inspector's transfer to Judicator, through Liane, Pantheon's museum teleport, Kekropus and Eindburgh. **764, 765:** Hansen's and Lugonnes' dailies for fighters and mages; the General's Badges set a reward tier of one to ten (one formula for Java's ten branches). **901:** Rooney's lavasaurus daily; the count closes on the kill after the fortieth fragment, as written. F176 on the four start buttons; F201.
- Level 76 is done but for 10800, which waits for 10799.
- Census: 215 ported; 76–84 35/94.

**New quests, batch 32 (78–80: 254, 450, 451, 455, 492, 645, 902, 10501, 10503) — done 2026-12-18.**
- **10501, 10503:** Olf Adams' soul cloaks, one to three fragments for each player of the command channel or party in range when Zaken or Scarlet van Halisha dies; `QuestCtx::players_for_each` ports `executeForEachPlayer`. **254:** Gilmore's seven Dragon Valley dragons for a Vesper weapon. **450:** the grave robber warriors, who walk off with a quest timer keyed by the warrior or turn on the player. **451:** Lucien's five altars. **455:** the Separated Souls' baby dragons, a roll on the reward table each. **492:** Zenya's relics (`QuestCtx::is_dual_class_active`). **645:** Karuda's burial items, with the old Cursed Grave Goods payout kept. **902:** Mathias' three routes. F176 on the start buttons; F202.
- New test module `level_80_tests`; `affect_tests::put_in_party` is shared with it.
- Left at 78–80: the Seven Signs series (192–198; 198 has an instance), 10374–10376 and 177 and 456 (instances).
- Census: 224 ported; 76–84 44/94.

**New quests, batch 33 (79: the Seven Signs, 192–197) — done 2026-12-18.**
- **192:** Croop's inquiry, the suspicious-deaths movie and the teleport home after it. **193:** Jacob's necklace for Cain, Eric's herb, and Shilen's Evil Thoughts fought with Cain healing from the side. **194:** Colin's three disguises, as frog, child and native, for the Frog King's bead, Granny Tess' candy and Kuta's glove. **195:** John's identity card, Raymond's disguise, the password device's teleport and Shunaiman's contract on the shelf. **196:** Iason's Merchant of Mammon, who serves the player he speaks to first, and Shunaiman's four Seals of Binding. **197:** Lawrence's fight and Sophia's handwritten text. Java's script-wide busy flags (193, 196, 197) belong to the NPC that called the monster or merchant: busy while it stands. `QuestCtx::transform_id` and `stop_all_effects`. F176 on the start buttons; F203.
- New test module `seven_signs_tests`.
- 198 waits for its instance, with 10374–10376, 177 and 456.
- Census: 230 ported; 76–84 50/94.

**New quests, batch 34 (81: the Dragon Valley line, 10452; and 10800 at 76) — done 2026-12-18.**
- **10530, 10798:** Kekropus' and Navari's letters on to Namo in Dragon Valley (10530's hint names the Den of Evil, as written: the client has no Dragon Valley line). **10531, 10532:** Namo's 200 kills in the northern and southern valley. **10799, 10800:** the Ertheia pair, 200 kills each, for 30 of one of six stones; 10800 (level 76) waited for 10799. **10534:** Stena's 50 hatchling flashes. **10452:** Sally's mushroom spores. F176 on the start buttons; F204.
- New test module `dragon_valley_tests`; `level_80_tests::kill_until` is shared with it.
- Census: 238 ported; 76–84 58/94.

**New quests, batch 35 (81–82: Queen Shyeed, the Stakato Nest, Namo's daily, Freya's cloak) — done 2026-12-18.**
- **146:** Kahman's fang of Queen Shyeed after In Search of the Nest (109). **240, 310:** Kintaijin's 25 Stakato Fangs, then the repeatable 500 Dirty Beads for an accelerator and a jewel. **787:** Namo's Ertheia daily, 50 Dragon Bone Dust and then a box and a share of exp per hundred fragments, up to ten. **10502:** Freya's soul cloak, made from 10501; either mode of Freya counts. F176 on the start buttons.
- New test module `level_81_tests`; its `created` helper gives a quest a CREATED state, so a start-button test reaches the script's own checks rather than stopping at the missing state. `level_80_tests::new_day` is shared.
- Census: 243 ported; 76–84 63/94.

**New quests, batch 36 (82: the Beast Farm, Winds of Change) — done 2026-12-18.**
- **19:** Vladimir's veal to Tunatun. **20:** Tunatun's Jewel of Innocence, which taming a Beast Farm animal gives 5% of the time: `beast_farm` now calls the quest, as Java's `BeastFarm` does. **631:** Tunatun's repeatable 120 Prime Meat for a random Icarus recipe, pieces or spice. **237:** Flauen's letter to Iason Heine, errands to Roman and Morelyn, and Iason's choice of Helvetica or Athenia. **238, 239:** Helvetica's and Athenia's sequels; each one closes the other. F176 on the start buttons (631's accept restarted a quest under way); F205.
- New test module `level_82_tests`; the taming hook is tested with the Beast Farm in `area_scripts_tests`.
- Census: 249 ported; 76–84 69/94.

**New quests, batch 37 (82–84: the Monastery of Silence, 278, 452, 10418) — done 2026-12-18.**
- **10288:** Dominic's letter by Aquilani to Greymore, and Aquilani's teleport to him afterwards. **270:** Greymore's Tattered Monk Clothes, traded by the hundred; it needs 10288. **457:** Gumiel, led out of the monastery in ten minutes. **464:** the Strongbox of Promise and Sophia's eight friends. **278:** Tunatun's 300 Sel Mahum Manes. **452:** Jakan's lost soldiers. **10418:** Jeronin's Zaken. F176 on the start buttons; F206.
- `addItemTalkId`: `QuestScript::item_talk_items` and `on_item_talk`, reached from an item page's `item_<objectId>_Script <Name>` link. 756, 10301, 10303 and 10304 use it too. `QuestCtx::npc_stop_follow`.
- New test module `monastery_tests`.
- Census: 256 ported; 76–84 76/94.

**New quests, batch 38 (82: Rafforty's line to Freya, Fade to Black) — done 2026-12-18.**
- **10283:** Rafforty, Kier's sculpture, Jinia. **10284:** Jinia's three stories, then Kegor in the Mithril Mine. **10285:** Jinia, Kegor and Sirra, then the Ice Queen's Castle. **10289:** Greymore's Anays, for a Moirai recipe. F176 on the start buttons; F207.
- Instances (from R17): JiniaGuildHideout1 and 2 (templates 140, 141), MithrilMine (138). From R18's Freya: IceQueensCastle (137, the prologue), FreyasSteward, and Jinia at the gate, whose two fight buttons wait for IceQueensCastleBattle. 10286 and 10287 wait for that fight too, with hideouts 3 and 4.
- Engine: `broadcast_from` sent only to the open world, so an NPC's line inside an instance was heard by nobody in it and by anyone on the same ground outside. It now keeps to the object's instance, and the HP bar, movement stops, turns, NPC regeneration, visual casts and the class-change flash go through it.
- Ground items carry their dropper's instance since the Pailakas (R17): seen, picked up and removed with it.
- New test module `freya_line_tests`.
- Census: 260 ported; 76–84 80/94.

**New quests, batch 39 (82: the fight with Freya) — done 2026-12-18.**
- **10286:** Jinia and Sirra in the hideout, then Freya's fall. **10287:** Jinia and Kegor, for a Forgotten Scroll. F176 on the start buttons; F208.
- Instances: JiniaGuildHideout3 and 4 (145, 146, from R17); IceQueensCastleBattle (139 easy, 144 hard) and Sirra's page, which ends R18's Freya. Both need a command channel of level 90: 7–21 people on easy, 14–21 on hard.
- Engine: instance re-entry stamps (ON_ENTER, ON_FINISH), `removeBuffs`, and the Party, CommandChannel, CommandChannelLeader, GroupMin, GroupMax and Distance entry conditions, so every template that has them is now gated as in Java.
- Engine: an NPC or pet that is casting refuses a second cast, as `SkillCaster.checkUseConditions` does. A baby pet's second heal no longer replaces its first; the old test had recorded that.
- Census: 262 ported; 76–84 82/94.

**New quests, batch 40 (79–84: Completely Lost, Seven Signs goes on) — done 2026-12-18.**
- **454:** the Injured Soldier's escort to Ermian. His rush at players, which Java ends with the first blow he takes, is left out: his template can neither fight nor be attacked. **198:** Franz in the hideout, Shilen's Evil Thoughts. **10292:** Elcadia's two tests, Hardin. F176 on the start buttons; F209.
- Instances (from R17): SSQHideoutOfTheDawn (113), SSQElcadiasTent (158).
- Census: 265 ported; 76–84 85/94.

**New quests, batch 41 (81–84: the end of the Seven Signs line) — done 2026-12-18.**
- **10293:** Sophia, Elcadia and Solina's biography in the library. **10294:** the right book in each of the four watchers' rooms. **10295:** four relics, four guardians, the trap and Solina. **10296:** Etis, then Elcadia, Hardin and Franz. F176 on the start buttons; F210.
- Instances (from R17): SSQLibraryOfSages (156), SSQMonasteryOfSilence (151).
- Engine: an instance spawn line places all of its `count` (it placed one; the 1,368 lines that have it are in 23 templates, of which only the monastery is in use yet). An NPC teleported in mid-walk stops first, as in `teleToLocation`; it used to walk on from where it had been.
- Open: instance `<territories>` are not read, so a line without coordinates is placed at 0, 0, 0. None of the ported instances has one; the 14 templates that do are listed under R17.
- Census: 269 ported; 76–84 89/94.

**Factions, and new quests, batch 42 (85: the Hunters Guild's dailies) — done 2026-12-18.**
- **Factions** (`character/faction.rs`): the eight factions' points, levels and messages, `RateQuestRewardFP` and the factions window (`RequestUserFactionInfo` 0x119, `ExFactionInfo` 0x199). About 70 quests pay or ask for them.
- **665:** Arcturus's bosses, one for a new member, one or two from amity level 4. **667:** Anakim or Lilith, and a Faction Amity Token doubles the points. **666, 668–673:** one script for seven lists of bosses, with Arcturus or Colin. F176 on the start buttons; F211.
- Datapack text left as it is: 665's pages call Arcturus "Truth Seeker Devianne" and its refusal names the Unworldly Visitors, copied from another quest.
- 667 can be finished since Anakim and Lilith came (R18).
- Census: 278 ported; 85–99 9 more.

**New quests, batch 43 (85–86: Penny's basic missions) — done 2026-12-18.**
- **561:** the way to Harnak's ruins by Elisa and Milia, then Hadel's 580 (200 ghosts). **562:** Lapathia's 581 and 582. **563:** Vollodos's 583 and 584. All three pay Adventure Guild points. 581–584 are one script. F176 on the start buttons; F212.
- Census: 286 ported; 85–99 17 more.

**New quests, batch 44 (86–93: the Fairy Settlement and the boss missions) — done 2026-12-18.**
- **565, 566:** the Fairy Citizen's 585 and 773, Nerupa's 586 and 774; one script with 562. **571–573:** five field raid bosses by the player's own hand. **574, 576:** Spicula Zero and Spezion, with the party. F176 on the start buttons; F213.
- **LargeCocoon** (from R19): the cocoons, their guards and what is inside; 586 hunts what it spawns. 466 and 10305 will count the cocoons broken.
- 574 and 576 can be finished since Nornil's Garden and Spezion (2026-12-19). A cocoon's guards stay until killed and come again with every respawn of it, as in Java.
- Datapack text left as it is: 565 and 566 talk of Lapathia, Bella and the Altar of Evil throughout, and refuse with the Blackbird Clan's amity.
- Census: 297 ported; 85–99 28 more.

**New quests, batch 45 (85–99: Kartia's Labyrinth) — done 2026-12-18.**
- **Instance 205–210:** levels 85, 90 and 95, alone or with a party. Room 1: three stages of three waves (a party five), prisoners to save, and alone the Life Plunderer. Room 2: the Watchman. Room 3: three stages (five), then Zellaka, Pelline or Kalios, with the saved prisoners as support. F214.
- **Helpers:** Adolph, Barton, Hayuk, Eliyah with three spirits, and Elise, less the one sent off; they keep up, fight, use their skills and heal. Adolph's death ends it.
- **494–499:** the Researcher's daily for each boss. **564, 570:** Penny's missions, paid by those dailies.
- Engine: instance template `<parameters>` (values, skills, places), the `PartyLeader` entry condition, a refusal's own page, zone bounds given the wrong way round, starting and stopping a walking route from a script, NPCs that stay where a script leaves them.
- Not ported: the Watchman who flees at half HP (dead code in Java). Detection zone 1's teleport (12022, 12027, 12032) has no flag in Java; nothing happens there.
- Census: 305 ported; 85–99 36 more.

**New quests, batch 46 (93–95: the Isle of Souls and the Seal of Shilen) — done 2026-12-18.**
- **10386, 10387:** Mysterious Journey and Soulless One. **587, 588, 752, 753:** Hesed's and Verna's dailies. **493:** Georgio's. **567–569:** Penny's last three missions, paid by those dailies. F176 on the start buttons; F215.
- Engine: a creature dies below half a point of HP, as in Java's `CreatureStatus` and `PlayerStatus`; the port waited for 0, and Verna's Vaccine (twice half a Golem Generator's HP) left one alive with a billionth of a point.
- Open: 588, and 568 which wants it, cannot be finished: nothing spawns the Spicula Larva (23304), in this chronicle's datapack or any other of Java's. 10387 can be finished since Nornil's Garden (2026-12-19).
- Datapack text left as it is: 567–569 and 587 are told in the Altar of Evil mission's words (Lapathia, Bella, Devianne).
- Census: 315 ported; 85–99 46 more.

**New quests, batch 47 (88–90: the Ancient City of Arcan's story) — done 2026-12-18.**
- **10301, 10302:** Blackish Red Fog, by Lada's letter, and the rumors of Arcan. **10303:** the Trace of Decaying Darkness, for Jonah or the Mysterious Priest. **10304:** For Forgotten Heroes. **10305–10307:** the fairies' cocoons (`LargeCocoon` counts them) and Kimerian. **10310–10312:** the Garden of Genesis. **466:** Asterios' daily. F176 on the start buttons; F216.
- Engine: `ActionType::StartQuest`; an item with it and no handler fires `on_item_talk`.
- 10304 can be finished since Fortuna (2026-12-19); 10306, 10307, 10311 and 10312 no longer wait (Kimerian and Apherus, 2026-12-19). 10301's step 3 plays a scene on the way into Arcan (the Tainted Dimension, 2026-12-19), which the quest does not need.
- Census: 326 ported; 85–99 57 more.

**New quests, batch 48 (88–95: the Garden of Genesis, Spezion's prison and the Orbis Temple) — done 2026-12-18.**
- **468, 469:** Selina's and Horpina's dailies. **465, 749:** the Fairy Settlement's. **10315–10318:** the Prison of Darkness, Spezion and the Orbis Temple. **462:** Lydia's daily. F176 on the start buttons; F217.
- Open, for want of spawns in Java: 465 (nothing frees a Fairy Citizen, 32923), 749 (Rafini, 34356, stands nowhere) and 462 (none of the ten champions, 25760–25770).
- 10316, and 10317 and 10318 after it, waited for Spezion's fight (done 2026-12-19).
- Census: 335 ported; 85–99 66 more.

**Kimerian (R18) and Apherus (R19) — done 2026-12-19.**
- **Instance loader:** a group's `<territories>` and `<banned_territory>`, `respawnRandom`, and a spawn line's `<parameters>`, which had gone to the template's own. A leader placed by a template brings its escort, into its instance. The `NoParty` condition.
- **Kimerian (161):** the hideout, its helpers, flute, images and traps, the illusion at half HP and the flight; it ends 10306 and 10307. **Apherus:** the keys from the Lookouts' packages, the gates, the prison and the boss. F218.
- Differences: the helpers follow the one player inside, whom Java had them first see; an image of Kimerian brings no escort. Script zones tell only of players, so Apherus looks each second whether he is outside his prison.
- The area's other three scripts (Statues, GardenWatchman, GenesisVines) are still to do.

**Spezion (R17, R18) — done 2026-12-19.**
- **PrisonOfDarkness (159):** a party of seven scattered over the garden, the records at the moving escape device, three time bombs with their doors and guards, Spezion's Pawn, the Lattice, the lair and Spezion. It ends 10316 and 576. F219.
- **Cannon, PresentSpezion:** the four cannons before the Headstone, their light, and the memory fragments that open the prison.
- **Entry condition `Item`,** which takes the item from each member once they are in.
- As in Java: the Headstone's epic battle (Frightening Memory Fragment) has no instance; the four cannons in the lair (33288–33291) do nothing, though the line on the screen says Spezion changes only in the light; the Escort Warriors have no AI of their own.

**Nornil's Garden (R17) — done 2026-12-19.**
- **NornilsGarden (231):** for a party of 2 to 7 of levels 93–99, by its leader: three halls of Boz generators, their clones and doors, and Spicula Zero with his five skills. It ends 574 and 10387. F220.
- As in Java: the door that shuts at the first blow to Spicula Zero does not open again, so a party that falls there has to let the garden close and start anew (no re-entry time is set before his death); his death brings six more clones; Dark Breath (15238) has no effects.

**Fortuna (R17) — done 2026-12-19.**
- **Fortuna (179):** for a party of seven of levels 90–95: twenty-seven waves, the bosses Yui, Kinen, Konyar, Lesyinda, Mukshu and Hornafi, Yoentumak, and Ron. It ends 10304. F221.
- Mukshu's place, beside Hornafi, is ours. As in Java: the button for coming back lets in any party member while fewer than seven are inside, whatever their level, and the instance closes as soon as nobody is in it. Konyar keeps one shape.

**New quests, batch 49 (95: the Guillotine Fortress) — done 2026-12-19.**
- **10377–10380:** the three tombstones, the mandragoras, Scaldisect the Furious and the Guillotine of Death. **751:** Roderik's daily. F176 on the start buttons; F222.
- **GuillotineFortress, Spirit** (from R19): the Chaos Shield, the Proof of Survival and the spirits' laments.
- As in Java: in 10380 every party member at cond 1 has his own chance in twenty to call the Guillotine of Death, so several may come. The Tombstone of the Guillotine (33717) has no page in the datapack and opens no window.
- Census: 340 ported; 85–99 71 more.

**New quests, batch 50 (85: Herphah's lessons) — done 2026-12-19.**
- **10560–10565:** clans, the guide's buffs, the death penalty, and the first six amity levels with Penny's Adventure Guild. F176 on the start buttons; F223.
- 10562's need of 10561 is ours, after its pages; Java asks for the level alone. As in Java: the pages that refuse Ertheia are never shown.
- Census: 346 ported; 85–99 65 more.

**New quests, batch 51 (95: Best Choice) — done 2026-12-19.**
- **10566, 10575–10579:** Herphah's five missions for premium players: fishing, enchanting, augmenting, soul crystals and attributes. F176 on the start buttons; F224.
- Engine: scripts hear of a cast that is over (`on_fishing`) and of an item enchanted, augmented, ensouled or given an attribute (`on_item_improved`).
- **Bait could not be hooked:** using it did nothing, so nobody could fish. It now goes on beside the rod, and comes off with it. Java lets any item with a body part be worn, the armour coupons among them; here only bait.
- As in Java: 10566 asks for premium, so with the premium system off nobody can begin it; any catch counts for 10575; every element of 10579 gives the fire stone, the only one there is. 10576 and 10579 have no page for some refusals and say there is no quest.
- Census: 352 ported; 85–99 59 more.

**New quests, batch 52 (93–97) — done 2026-12-19.**
- **10567:** Penny's Special Mission: Nornil's Garden, a third one for `isle_of_souls_missions.rs`; it wants 10386 and 10387. **10571:** Tarti's fifty Dimensional Traces. **10594:** Fergason's Scheme. F176 on the start buttons; F225.
- **Ruine** (from R19): the way to the Dimensional Crack (95+) and the Dimensional Rift (100+), which 10571 needs.
- Census: 355 ported; 85–99 56 more.

**New quests, batch 53 (97: the Seed of Hellfire) and Tauti (from R18) — done 2026-12-19.**
- **10381–10384:** To the Seed of Hellfire, Day of Liberation, Fergason's Offer, An Audience with Tauti. F176 on the start buttons; F226.
- **TautiWarzone (218, 219):** for a command channel of 7 (common, 95+) or 14 (extreme, 97+) to 35: the hall of the Kunda, Zahak's guard and his key, the lair, and Tauti with the axe at 15% of his HP. 10382 wants the common one, 10384 the extreme.
- The entrance takes a Mark of the Resistance (common) or Aku's Mark (extreme) from everyone, as the pages and the items say; Java's templates ask for none, and name each other's page for a low level. Both are put right on loading (`instance_data.rs`). The marks come from 754 and 756.
- **Not from Java:** Tauti casts. Java leaves both forms without skills; here one of the set in the data, every ten seconds, at whom he hates most. Which and how often is the port's choice.
- Census: 359 ported; 85–99 52 more.

**New quests, batch 54 (97: the Seed of Hellfire, second part) — done 2026-12-19.**
- **754, 755, 756, 782, 10705:** Sizrak's and Aku's dailies, Zahak's Petra, Sizrak's trade, and the second audience with Tauti. F176 on the start buttons; F227. The marks for the Temple of Tauti come from 754 and 756.
- **Not from Java:** nothing there drops Zahak's Petra (35702), so 756 could not begin. The Lesser Zahaks (19270) have it here: 50%, for each of the party of 97+ who has none and has not done 756 today.
- Census: 364 ported; 85–99 47 more.

**Octavis (R18) and his quests (95) — done 2026-12-19.**
- **Orbis Temple's arena** (templates 180 common, 181 extreme) and Lydia at its door: Octavis drawn by his beast, open to blows while it is below half its HP; on foot, with gladiators and beasts of the arena; and alone. A command channel of 95+ (7–35) or 97+ (14–35).
- **10351, 10354, 10704:** the common Octavis, the extreme one, and his soul again. F176 on the start buttons; F228.
- **Not from Java:** in the first stage neither Octavis nor his beast did any harm, as their own AI is off. The beast uses 14023 and 14024 here and the extreme Octavis 14025, the skills of their `<parameters>`, every ten seconds. The common one's only skill (14285) has no effect in the data, so he does nothing himself.
- Walkers: the sweep runs every tick, so a walker sets off 0.1 s plus the node's delay after arriving, as Java's `ArrivedTask` (2026-12-21).
- **Open:** the last Octavis picks three of his five skills (14279–14281, "Octavis' Influence") as often as the other two, and these are casts of 5 to 12 s with no effect in the data. The arena's Influence (18984) has three heavy area skills (14028, 14029, 14243) that nothing in Java uses; they may belong together.
- Census: 367 ported; 85–99 44 more.

**Istina (R18) and her quests (90, 97) — done 2026-12-19.**
- **Istina's Cavern** (templates 169 common, 170 extreme) and Rumiese at its door: the mark on a tank and the death blow, the reflection, the acid (and her creations in the extreme cavern), and at her last percent the ballista, which the raid has half a minute to charge. A command channel of 90–95 (7–35) or 97–99 (14–35).
- **149, 150, 10703:** the common Istina, the extreme one, and her soul again. F176 on the start buttons; F229.
- **Port fault fixed, in every fight:** a monster that cast a beneficial skill on itself in battle came to hate itself and could turn its blows on itself. Java gives that hate, and `onSkillSee`, only for a player's or a summon's cast; now so does the port.
- `QuestCtx::attack_damage` is the `damage` of Java's `onAttack`.
- **Open:** Java never finished her. The three zones of her Authority are not in the data, so it only warns; her frenzy (14220), the seal (14216), which the Energy Control Device (17608) is for, and her orders are named in comments alone. The device can be had and used, and does nothing.
- **Open:** nobody of level 96 can enter either cavern, as in the data.
- Census: 370 ported; 85–99 41 more.

**Teredor (R18) and his quests (85) — done 2026-12-19.**
- **Teredor's dwelling** (template 160) for a party of 5–7: the eggs that hatch when somebody comes near, the beetles that hatch them sooner, the Teredor who is not the real one, and the real one, who walks off in poison at 80, 60, 40 and 20%.
- **459, 460:** Teredor himself, and twenty fragments of his eggs, each once a day. F176 on 459's start button; F230.
- **Port faults fixed, for every walker:** a fight now halts a route, which goes on to the same node afterwards (`WalkingManager.stopMoving`); a node's `run` flag is honoured (969 nodes have it, and everybody walked); an NPC more than 3000 from its route starts at the first node.
- **Port faults fixed, in every fight:** an NPC made untargetable is let go by whoever had it targeted, and their attack and cast stop. A monster whose own harmful skill landed on it hated itself and struck itself; the eggs killed themselves so. A monster's area skill no longer takes other monsters for enemies when the caster is a plain NPC, such as the poison cloud.
- **Open:** his shields (14114, 14115), his rage (14116) and further orders to the eggs are in Java's comments alone.
- Census: 372 ported; 85–99 39 more.

**Earth Wyrm Trasken (R18) and his quest (98) — done 2026-12-19.**
- **His cave** in the open world and Daichir at its door: a party or command channel of 49–112 from level 85 (`GrandBoss.ini`). The tentacles (27 of 41), the Teredors (18), the tail, and Trasken himself, who faints at 40 and 30% and swallows those beside him; his heart has to fall within nine minutes. The fight is `World::trasken`; his death, day of return and status go through `grand_boss`, and the administrator's page has him too, with its two buttons.
- **759:** Trasken, once a day. F176 on the start button; F231.
- **The port's own:** Java has the hall, the limit (7, 14 or 21 by the raid's size) and the messages, but no way in. Here the fainted wyrm swallows whoever is alive within 700 of him (he measures 500).
- **Open:** his body strikes (14337–14339) have no effect in Salvation's datapack and are only shown (see "Still open: what Salvation's datapack leaves out"). The tail first moves after 50 minutes and he after 150, as in Java, then every 30 and 70 s; the first two look like a slip of the pen there.
- **Open:** 10818 (99), which counts Trasken, came with 10817; it asks for Ekimus where its pages say Beleth.
- Census: 373 ported; 85–99 38 more.

**Beleth (R18) and his quests (99) — done 2026-12-19.**
- **His chamber** in the open world and the Wormhole that leads there: a party or command channel of 49–350 (`GrandBoss.ini`). Five minutes after the first player is in, the scene; then 32 likenesses a minute apart, of which one is the right one; after the fifth, Beleth. Then the second scene, the priestess, and the coffin, whose ring is for the raid's leader. What lasts from one moment to the next is `World::beleth`.
- **10455, 10459:** Elikia's letter to Leona Blackbird, then Beleth or Darion for her. F176 on both start buttons; F232.
- **The port's own:** his statuses are those of the other bosses (1 waiting, 2 fighting, 3 dead; Java has 1 and 2), as the administrator's page reads them.
- **Port faults fixed:** Teredor's gestures were sent as a player's, so nobody saw his.
- **Open:** Darion (25603) has no spawn in the data, so 10459 needs Beleth. The coffin and its heir outlast a restart (F270).
- Census: 375 ported; 85–99 36 more.

**Anakim and Lilith (R18) — done 2026-12-19.**
- **One script for both** (`anakim_and_lilith.rs`), in the Disciple's Necropolis and the Catacomb of Dark Omens: a command channel of 98–120, of level 90–94 or 85–89 (`GrandBoss.ini`), 224 or 251 guards, two seal remnants who flee when hurt, then the chamber and an hour for the boss. They return on days of the week: Anakim on Tuesday 21:00 and Saturday 16:00, Lilith on Thursday 21:00 and Saturday 14:00, in UTC like the sieges.
- **667** can be finished now; F233.
- **Port fault fixed, for every script:** a monster that a script places in the open world now brings its escort (`Spawn.initializeNpc`); only those in instances did. Three tests had the smaller numbers: Enraged Narsides (10776), the Needle Stakato Captain (10791) and the Royal Guards of Apherus.
- **The port's own:** a remnant who has fled stays at its new place; the monsters' AI drew it back at once.
- **Open:** the administrator's page does not know the two, as in Java.

**Zaken (R18) — done 2026-12-19.**
- **The Cavern of the Pirate Captain** (`cavern_of_the_pirate_captain.rs`), instances 133 from 55 and 135 from 90: thirty-six candles in fifteen rooms on three floors, four blue ones at the corners of his room, his crew at every red one, and the sealed Vorpal jewels for a difficult Zaken dead within 5, 10 or 15 minutes. 10418 and 10501 can be finished now; F234.
- **New hook:** `QuestScript::on_instance_leave` (`onInstanceLeave`). The Crystal Caverns use it.
- **The port's own:** Zaken comes when he shows himself. Java puts him there at once, unseen and unable to act.
- **Open, in the datapack:** the Pathfinder Worker says that one to three parties may enter, but both instances ask for a command channel, so a single full party is refused; and his page on the nighttime Zaken leads nowhere, for that instance does not exist.

**Tiat and the Seed of Destruction (R18, R17) and his quests (93) — done 2026-12-19.**
- **The fortress** (`seed_of_destruction.rs`, Java's `Stage1`), instance 110 for a command channel of 7 to 35 from 93: the garrison, the square, the obelisk, three devices, the throne's two, and Tiat. Who stands where comes from `SeedOfDestruction.xml` (`data/seed_of_destruction.rs`).
- **The seed's state** (`energy_seeds.rs`, the half of `GraciaSeedsManager` that does something; `GraciaSeeds.ini`): ten dead Tiats open the Seed of Destruction to all for twelve hours. `//gracia_seeds`, `//kill_tiat`, `//set_sodstate`, and `RequestSeedPhase` → `ExShowSeedMapInfo`.
- **EnergySeeds**: 301 places in the Seeds of Destruction and Annihilation.
- **New quests:** 777, 779 (Sergeant Allenos); F235.
- **Doors inside instances block.** They opened and shut to the eye only: walking, sight and path-finding went by the world's own door of that id. This holds for every instance with doors. `GeoEngine::within(instance)`, `World::geo_of(oid)`. An instance's door can be broken down too (`setIsAttackableDoor`), and a door's packet carries its true HP.
- **New for scripts:** `on_trap_triggered` and ownerless traps (`trap::lay`), `npc_sees_silent_move`.
- **The port's own:** what a device sends holds the door or the throne instead of walking home.
- **Open, as in Java:** state 3, the seed's defence, was never written; and the Seed of Infinity has no state.
- Census: 377 ported; 85–99 34 more.

**Baylor (R18) and his quest (97) — done 2026-12-19.**
- **Baylor's prison** (`baylor_warzone.rs`), instance 166 for one party of seven from 97 to 99, through the Crystal Prison Entrance Portal of Parnassus: whoever comes to the middle of the hall sets off the entrance, and after it two Baylors fight at once. One dead Baylor closes the prison to the party until the next morning.
- **New quest:** 180 (Fioren of Parnassus); F236.
- **Open, in the datapack:** the instance allows 21 players, but asks for a party and the script refuses a command channel, so it is always exactly one full party.
- Census: 378 ported; 85–99 33 more.

**The remaining 177 quests (R16) — done 2026-12-19, in one block.**
- Every quest of Salvation's that has a script and was not ported yet, from 40 to 10883: the faction dailies (Mother Tree Guardians, Giant Trackers, Blackbird Clan, Unworldly Visitors, Kingdom Royal Guards, Hunters' and Fishing Guild), the dragons' callings, the Blacksmith's Soul, the Exalted's road (10811–10827, 10873–10883) and what hangs on them. F176 on the start buttons; F237. `Q00837`–`Q00840` and `Q10558` are empty shells in Java and are not quests.
- **Instances:** EvasHiddenSpace (10369) and AdventOfDelusion (10376).
- **The Exalted rank** (Java's noble level 2): `Player::is_exalted`, kept as `characters.nobless` 2, shown in UserInfo, CharInfo and the administrator's view; 20 clan-mission points. 10823 gives it.
- **New hooks:** `on_world_chat`, `on_ability_points_changed`, `on_castle_siege_finish`, `on_monster_kill`, `on_agathion`.
- **The robot** (`tests/quest_robot_tests.rs`) takes each of the 177, presses every button of its pages, hunts its monsters and must finish it; `STUCK` lists the 18 it cannot, with the reason. `tests/quest_block_tests.rs` covers those that need an instance, a skill, an agathion or a raid.
- **Waiting on what is not ported.** In the game these cannot be finished yet:
  - instances (R17): 10456 the enchanted megaliths (833, 835 and 10882 came with the Mystic Tavern, 10555–10557 with the Balthus Knights);
  - 511 and 726 the fortresses, which Java cannot begin either. (10748, 10749, 10766, 10767 and 10877 can be since the Ceremony of Chaos, alchemy and the Monster Book came with R21.)
- **Open, in the datapack:** 10529's monsters (29326, 29327) and items (48836, 48837) do not exist. No spawn: Ekimus 29251 (10818), Merlot 34019 (10824), Camille and Kain 26236, 26235 (10883). No source: the marks of 10824, the fish stew 47887 of 10876.
- Census: 555 of 557. This said that the other two were ported inside a group file. They were not: 10385 and 10472 were missing, and came with the instances of the past (below). **557 of 557 since.**

**Balok (R18) — done 2026-12-19.**
- **His prison** (`balok_warzone.rs`), instance 167 for a party of seven from 97 to 99, through the same portal as Baylor's: two films, his eight wardens at 85% of his health, whom he calls up one by one from 50% and feeds on, the cells he throws people into (a warden's key opens them), and Hell's gate with four disciples at 25%. 181 can be finished now; F238.
- **The port's own:** a warden on its way thinks of nothing else, and he feeds on it again while it lives. His body stays where he fell, to be swept; Java takes it away with everything else.
- **Open, as in Java:** his skills 14366, 14247 and 14727 are in the data, but no script uses them. A heal cast behind his back counts as a skill there.

**Lindvior (R18) — done 2026-12-19.**
- **The Altar of Sacrifice** in the open world (`lindvior.rs`), and Kato Sicanus who lets in a party or command channel of 49–112 from level 99 (`GrandBoss.ini`). Four generators to turn on and then to charge, three charges each, while his brood comes for them; a generator lost is the fight lost. Then Lindvior himself: on the ground, in the air from 80%, down at 70%, up at 50%, and landed for good at 25%, with his whirlwinds at 75 and 35%. Lionel Hunter runs through Rune meanwhile. 10453 can be finished now; the administrator's page shows him; F239.
- **The port's own:** one stream of brood at a time, begun anew with each form. The generators and their guards stand exactly on their marks. Guards charge the generator they stand by. What is seen of him during the charging attacks nobody. His body stays where he fell, to be swept.
- **Left out, as in Java, where it cannot be reached:** Lindvior's Attack (15600), whose power in the data, 334255, would kill anyone; Wind Pull has 34255.
- **Open, as in Java:** the Scales of Lindvior (37495) have no use in the datapack, and none fall in his last quarter. Whoever strikes him from outside the altar dies. `LindviorScene`, his flight over the Keucereus base, came with that area (R19).

**Helios (R18) — done 2026-12-19.**
- **His throne above the Superion** in the open world (`helios.rs`), and Kekropus in Giran, who takes anyone up to the Superion and sends up a party or command channel of 70 from level 99 (`GrandBoss.ini`). Helios shows himself ten minutes later. Three forms: with twenty of his escort; with twenty more, the two lightning spears, their watchmen and the siege cannon Leopold; and the last with Leopold again, the Kamael Origins from 80% and the Pranarach shield at half, which only the Particle Dissolver takes away. The raid has five hours. 10859 can be finished now; the administrator's page shows him; F240.
- **The port's own:** his body stays where he fell, to be swept.
- **Open, as in Java:** members more than 1000 from Kekropus count for the 70 but are left behind; a raid that leaves keeps the throne shut until its five hours are over; Throne of Agony (16611) and Plasma Wall (16615) have power 157 in the data, his other spells 15000.

**Ramona (R18) — done 2026-12-19.**
- **The controller room of the Superion** in the open world (`ramona.rs`): whoever has a key card (47126) opens its door; with seven in it (`GrandBoss.ini`) the MP Controller can be broken, the door shuts and Queen Ramona comes. Second form at 75%, third at 50%, each with seven more of her escort; the four generators give way at 5–10, 15–20, 25–30 and 35–40 minutes. Twenty minutes for each form; a quarter of an hour without a blow ends it. Her day of return (72 ± 48 hours) is a server variable, as in Java; she is not on the administrator's page. 10569 and 10858 can be finished now; F241.
- **The port's own:** the first three generators strengthen the Queen and her escort directly, every half minute (attack, defence, healing).
- **Open, in the datapack:** the fourth generator's Eradication (16734) is unfinished there, so it only lights up.

**Kelbim (R18) — done 2026-12-19.**
- **The Atelia Castle** in the open world (`kelbim.rs`), by the Teleport Device in the Atelia Fortress, for a party or command channel of 21–35 (`GrandBoss.ini`). He comes five minutes after they are in, calls more of his guards at 80, 60, 40, 20 and 5%, and shakes the place every minute or two. A quarter of an hour without a blow ends it; after his death the castle stays open for half an hour, with a device out. 10841 can be finished now; the administrator's page shows him; F242.
- **New:** `npc_set_raid_minion` (`setIsRaidMinion`), for his guards and Ramona's escort.
- **Open, in the datapack:** the four spells that shake the place have no effects there, so they are only seen. The Atelia Safety Device (26130) is named in Java and never comes. The fortress's inner doors are shut by his death, and an hour after two Trial Guardian Captains have opened them (`atelia_manager.rs`).

**Anais, Queen Shyeed and LimitBarrier (R18) — done 2026-12-19. R18 is complete.**
- **Anais** (`anais.rs`): at the first blow and at 75, 50 and 25% he lights one of the four Divine Furnaces of the Monastery of Silence, out of which a Ward of the Grail comes after whomever he fights; F243.
- **Queen Shyeed** (`queen_shyeed.rs`): in the Stakato Nest for three hours, then back 12 to 24 hours after her death or her leaving, kept as a server variable as in Java. Killed, she leaves Full Authority (6171) to everyone in the nest until she returns. 146 can be finished now; F244.
- **LimitBarrier is not ported:** Java marks it `@Disabled`, and its script loader passes over it.
- **Open, in the datapack:** Anais stands nowhere there, nor does any script bring him, so 10289 and his part of 902 cannot be finished unless an administrator spawns him. The zone that strengthens the nest's monsters while Shyeed is there (200103) is commented out in Java.

#### The Pailakas (R17) — done (2026-12-19)

- **Song of Ice and Fire** (43, `pailaka_song_of_ice_and_fire.rs`), **Devil's Legacy** (44, `pailaka_devils_legacy.rs`), **Injured Dragon** (45, `pailaka_injured_dragon.rs`) and the castles' **Pailaka** (80–88, `pailaka_rune_castle.rs`); F245. Quests 128, 129, 144 and 727 can be finished. The fortress half (89–109, quest 726) is out of scope.
- **Engine:** `TeleportZone` (`teleportzones.xml`, 36 zones): 14 are the Injured Dragon's and six another instance's; the 16 of the open world (Orbis, Gainak underground, Superion) work now too. An NPC can be out of sight (`npc_set_invisible`), shown to GMs alone. Entry condition `HasResidence`, for castles. What falls in an instance lies in it.
- **Not ported:** the Varka's guard against blows from afar, whose rate none of these Varka has in the data.
- **Open, in the datapack:** Latana's Fire Breath (5717), her rage (5719) and the keg's own Boom Up (5714) have no effects, so they only show.

#### The past and the Nursery (R17) — done (2026-12-19)

- **Talking Island Past** (241, `talking_island_past.rs`), **Sanctum of the Lords of Dawn** (111, `ssq_sanctum_of_the_lords_of_dawn.rs`), **Disciples' Necropolis Past** (112, `ssq_disciples_necropolis_past.rs`) and the **Nursery** (171, `nursery.rs`); F246. 195 and 196 can be finished.
- **The two quests R16 missed:** Red Thread of Fate (10385), which opens the subclasses, and Winds of Fate: Encroaching Shadows (10472), an Ertheia's way to a dual class, with the round of the eight Awakening Masters. Every quest script of Salvation's is registered now, 557 of 557.
- **Engine:** the hook `on_social_action` (a bow before Lanya). A door opened by a skill or an item inside an instance opens there; it used to open the world's own copy. An NPC does not walk home in the middle of a cast.

#### Chambers for a party (R17) — done (2026-12-19)

- **Nightmare Kamaloka** (258, `nightmare_kamaloka.rs`), the six **Chambers of Delusion** (127–132, `chamber_of_delusion.rs`) and **Dark Cloud Mansion** (9, `dark_cloud_mansion.rs`), whose Contaminated Crystal is the way into the Crystal Caverns; F247.
- **Engine:** an instance's spawn line brings its own `<minions>`. Only a monster comes with the escort its template names (`Spawn.initializeNpc`), and not one with a `SummonPrivateRate`: the port gave one to every NPC, so each Black Stone Monolith had a golem and the Timak Orc Troop Captain (20767) began with the three it calls in.
- **Left out, as in Java:** the Dark Rider's breath (16574), commented out there.

#### Crystal Caverns and the Altar of Shilen (R17) — done (2026-12-19)

- **Emerald Square** (163, `crystal_caverns_emerald_square.rs`), **Steam Corridor** (164, `crystal_caverns_steam_corridor.rs`) and **Coral Garden** (165, `crystal_caverns_coral_garden.rs`), with their portal and its weekly schedule (`crystal_caverns.rs`), and the **Altar of Shilen** (194, `altar_of_shilen.rs`); F248.
- **Engine:** `NpcInfo` carries a name and a title by NpcString and no longer marks an untargetable NPC as targetable; a script shuts and opens a teleport zone per instance; a UI event takes parameters; a route that does not repeat ends on arrival at its last node, not after that node's delay (the golems' is 10,000 seconds); an NPC sees the skill of an item used on it on the spot.
- **Left as in the datapack:** nothing gives the Stronghold Fragment (17606).

#### Ashen Shadow Revolutionaries and the Command Post (R17) — done (2026-12-19)

- **Ashen Shadow Revolutionaries** (260, `ashen_shadow_revolutionaries.rs`), where quests 826–831 are done, and the **Command Post** (259, `command_post.rs`) with quest 824's Burnstein; F249.
- **Engine:** an instance template's `<misc isPvP>`: inside, every place is a PvP zone and none a peace zone. Gludin is a peace zone, where no harmful skill may be cast.
- **Left out, as in Java:** the Emergency Whistle (46404), which would call one of the freed vanguard to the third floor; it is commented out there.

#### The dimensions (R17) — done (2026-12-19)

- **The Dimensional Warp** (250, `dimensional_wrap.rs`), thirty-five floors, with its traps and archons; **Makkum in the Dimension** (10658, `dimension_makkum.rs`), so quest 10658 can be finished; and the **Tainted Dimension** (192, `tainted_dimension.rs`) with the Anghel Waterfall that leads into Arcan (zone 12015): a player on 10301's third step sees the scene, anyone else lands in the city. F250.
- The ceremony in the city, every other half hour, came with R19 (`arcan_city.rs`).
- **Left as in the datapack:** the salamanders of floor 31 come out on floor 30, where its generator is placed. The scene's spells have no effects, so they only show.

#### The castles' dungeons and Messiah's outer fort (R17) — done (2026-12-19)

- **The castle dungeons** (13–21, `castle_dungeon.rs`): three gangs for a party of the lord's clan, once a day for each castle, so quest 512 pays; and **Messiah Castle's outer fort** (265, `messiah_outer.rs`): twelve strongholds and 31 commanders for a command channel of 21 to 35; F251.
- **Engine:** a Sayune zone that is shut by default (`default_enabled`) takes off only where a script has opened it, per instance (`set_sayune_enabled`). The port had all twelve of the fort open.

#### Memory of Disaster and the Mystic Tavern (R17) — done (2026-12-19)

- **Memory of Disaster** (200, `memory_of_disaster.rs`): Hermuncus calls whoever may awaken, at login and with every level from 85 (`ExCallToChangeClass`, answered by `RequestCallToChangeClass`), and shows how the Dwarven Village fell and how the Dark Elves gave themselves to Shilen.
- **The Mystic Tavern** (`mystic_tavern.rs`): five seated around a crystal are told a story at random, of **Freya** (263, `story_of_freya.rs`) or **Tauti** (261, `story_of_tauti.rs`); so 833, 835 and 10882 can be finished. F252.
- **Engine:** the `on_call_to_change_class` hook; an NPC's weapon for the left hand; `npc_set_hp_share`, which Lindvior and Ramona had each for themselves; `instances::bring_in`, for members who do not ask themselves.
- **Left out, as in Java:** Kelbim's story (262), commented out there.
- **Left as in the datapack:** the tavern's knights (34175) cannot fight back. One golem of Freya's labyrinth may stand just under the floor of its zone.

#### The Balthus Knights (R17) — done (2026-12-20)

- **The start at level 80:** `BalthusKnights.ini` is read. 0 lets nobody begin as a Balthus Knight, 1 the premium accounts, 2 everybody; the server checks it at the creation too, with the people each class knows.
- **The instances:** the Hatchling Nest and Cage (269, 270, `hatchling_nests.rs`), Antharas' Nest (271, `antharas_nest.rs`) with its ten companions, the eight halls of the powers and Faeron Village (272–280, `balthus_powers.rs`); Tarti and Stig Mach in the camp (`balthus_npcs.rs`) and Tarti at the knight's side (`tarti_friend.rs`). 10552–10557 can be finished. F253.
- **Left as in Java:** the knights (34372) only stand beside the young dragons: Salvation's datapack makes them folk, which cannot fight, though `BalthusKnights.onSpawn` orders them to.
- **Left as in the datapack:** the companions' spells have no effects, so Elena heals nobody.
- Not tried in a client yet.

#### The people of Talking Island (R19) — done (2026-12-20)

- **The village** (`talking_island_folk.rs`): the lines and gestures of 35 of its people, those who stroll, the three couples on its roads, the children, the drill, the soldiers at their dummies, the guards of the Ruins of Ye Sagira; Milia, the Apprentice's Kukuri, the giants' minions below the museum and Hadel's way to the Reliquary and to Harnak. F254.
- **The Harnak Underground Ruins** (`harnak_ruins.rs`): 300 killed in a room raise the alarm, ten more within half a minute bring the demonic monsters for ten minutes. While they hold a room the spawn engine puts the twin in each monster's place (`who_spawns`).
- Milia's "Ask about the Airship Field" page (30006-2) already leads to the Gludio Airship Field through her teleport list; only `Milia.java`'s own `gludioAirship` event has no button, and none is needed.

#### Dragon Valley and the small areas (R19) — done (2026-12-20)

- **Those with a page** (`area_npcs.rs`): the Dragon Vortex, the mercenaries' and the separated souls' teleports, Mumu, Lykus, Eubina, Rotoeh, Leona Blackbird, the Warp Gate, Acateo, the devices of the Atelia Fortress, the Keucereus base, the Stakato Nest, the Mithril Mines and the Wall of Argos, the fortune teller.
- **The monsters** (`area_monsters.rs`): the Dragon Valley summoners and the leopard hatchlings, the knights, guards and Knoriks of the Lair of Antharas, the wind vortices, the Orc Barracks, the flower buds, Fury Kiku, the Isle of Prayer, the Garden of Genesis, the grave robbers, the corpse collectors, the wisps; with them Masa, Namo, Rakun and the Mercenary Captain. Four more callers are in the table of `talking_island_folk.rs`. F255.

#### The outposts, the camps and the wild areas (R19) — done (2026-12-20)

- **The outposts** (`orc_outposts.rs`): the seven who serve the allies of the Ketra Orcs, and the seven of the Varka Silenos.
- **The Sel Mahum Training Grounds** (`sel_mahum.rs`): the drill, the sergeant's death, the campfires, the cooks' rounds and dinner. New hook: `on_node_arrived`, at each stop of a walking route.
- **The wild areas** (`wild_areas.rs`): the Stakato Nest, the treasure of the Silent Valley, the Plains of the Lizardmen, Mimir's Forest, the statues of the Orbis Temple, the Cemetery.
- **Nerva's prisons** (`nerva_prison.rs`) with the eight Kaysens; **scenes** (`area_scenes.rs`): General Dilios and his guard, the Altar of Sacrifice, the patrol of the airship wharf.
- **In `area_npcs.rs`:** the Altar of Souls, the Giants' Cave, Klemis, Seyo. F256.
- **The engine:** a monster's spell for its friends around it now reaches the other monsters (241 NPCs have one); the port took no NPC for a friend.
- For a player, `Friend.checkAffectedObject` is ported in full (done 2026-12-21).
- **Left as in Java:** Seyo (32737) has no spawn. The cook's porridge and invulnerability, which never came about in Java, do here (F271).

#### The Seed of Annihilation, the Megaliths, the Atelia Fortress and the last areas (R19) — done (2026-12-20)

- **The Seed of Annihilation** (`seed_of_annihilation.rs`): the energies that change regions every Monday, the furnaces, the ways between the regions, the elites' escorts, Bomona, Nemo and the Maguens.
- **The Enchanted Megaliths** (`enchanted_megaliths.rs`): three stages, three hundred monsters each. 10456 can be finished now.
- **The Atelia Fortress** (`atelia_manager.rs`): the four strongholds, the commanders and their floors, the spies, the alerts, the doors of the Trial Guardian Captain.
- **Fantasy Isle** (`fantasy_isle.rs`): the parade and the evening with Leyla Mira. **Venom** (`venom.rs`), prisoner below Rune Castle. **The Dark Water Dragon** and **the succubi** of the Imperial Tomb.
- **Into the files there are:** Theorn, Rignos and Lailly; the tavern's employees; the portals of the Garden of Spirits; Lindvior's flight; the improved baby pets, who buff and heal. F257.
- **The port's own:** the guards on alert go after half an hour; Java leaves them there for good.
- **Open, in the datapack:** Fafurion's Reward (18485) drops nothing; the spells on the soldiers of the Atelia Fortress (16526, 16542) and Poisonous Atelia (23653) have no effects; 34202 of the tavern has no spawn.

Port in the order a new player meets content:
1. **Talking Island / starter zones and the newbie flow:** Salvation's tutorial and newbie quests and the starting-area AI.
2. **Core instances:** extend `instance_data.rs` to the full Salvation instance XML (6 → 175 templates), then Kamaloka, Pailakas and the level-band instances.
3. **Quests**, by level band. Use the 28 overlapping quests as a re-port warm-up.
4. **Area and boss AI** (17 → 61 areas, 11 → 31 bosses).
5. **Events** (7 → 20).

Track coverage with a census, the way `coverage_census` does for skills, instead
of a hand-kept list.

### Remaining work — inventory of 2026-12-14

Re-checked against Salvation's Java at `368d1d560b0`, not against this plan's
own notes. Method:
- **Skills:** `coverage_census::print_coverage_report`. 1 learnable skill is
  affected. Only fortress-bound effects are left (`Escape` FORTRESS, `TakeFort`,
  `TakeFortStart`) and `TeleportToNpc`. The skill layer is done apart from R20.
- **Quests:** `quest_census::dump_quests_tsv`. 67 of 557 are ported. The
  per-quest list is `target/quests.tsv`.
- **Scripts:** each of the 708 non-quest Java scripts (`ai`, `instances`,
  `events`, `vehicles`, `village_master`, `custom`, `features` and the handlers
  outside `handlers/skill`) was matched by class name against every identifier
  in `crates/`. A name match is not proof of a port, and a miss can be a port
  under another name. Every item is re-checked against the code when it is
  picked up.
- **Client packets:** `ClientPackets`/`ExClientPackets` entries that have a
  factory, compared with the opcodes `game_loop/client/dispatch.rs` routes.
  9 of 156 base packets are not routed, and 103 of 234 Ex packets.

The order puts what a levelling player meets first. Fortresses and the other
D7 systems come last.

**Mechanics and systems**
- **R1. Raina, subclasses and dual class.** `ai/areas/TalkingIsland/Raina`, `isDualClassActive`, original-class tracking, dual-class
  skills, the revelation tree, `RequestCallToChangeClass`, and the dual-class
  daily missions 3013–3024. Without it there is no in-game way to add a
  subclass.
  - **R1a, done 2026-12-14.** Per-slot vitality and the dual flag on
    `SubClass`; `isDualClassActive`/`hasDualClass` on `Player` (missions,
    the subclass exp cap, the Learner's awakened check and `ExSubjobInfo`
    read them). Saves: the `characters` row keeps the base class's level,
    exp, sp and vitality while a subclass is active, and every slot is
    written on each save (`storeCharSub`); before, a save on a subclass
    wrote the subclass's progress into the base row, the active slot was
    saved only on a class switch, and login loaded it as the base. Java's
    `addSubClass` (index, dual start level 85), `modifySubClass` dropping
    the dual class's ability points and revelations, `restoreDualSkills`
    at login and on a switch, `KNOWN_DUAL_SKILLS` noted on learn. F90.
  - **R1b, done 2026-12-14.** The Raina script with every event and
    `menu_select` ask 0–9 (add, replace, change, reawaken, an Ertheia's
    dual class, `AltDualClassWithoutQuest`'s upgrade), on a new quest-engine
    `menu_select` hook. `classList.xml` loaded; the class tree from
    `PlayerClass`. `MaxSubclass` clamps to 3 as in Java. F91, F92.
  - **R1c, done 2026-12-14.** `RequestAcquireSkill` and
    `RequestAcquireSkillInfo` for every type (class, transform, fishing,
    transfer, subclass, dual class, collect, alchemy, both revelations), in
    `skills/acquire.rs`; the class learn now follows Salvation's
    `checkPlayerSkill` / `giveSkill` (casting, transform and mount gates,
    prerequisites, `<removeSkill>`, dual-class level, "you have earned", no
    `AcquireSkillDone`). The trainers: Trandon (certifications and their
    skills, kept off the saved books and granted from `SubSkillList` /
    `DualSkillList` at login and on every switch), the Monk of Chaos, Avant-
    Garde, the alchemists, the healer trainers, the fishermen's
    `FishSkillList` and the `SkillList` bypass (35 folk pages). The three
    `FeeDelete*Skills` keys now have readers. F93.
  - **R1d, done 2026-12-14.** Hardin, the Agent of Chaos: the re-awakening
    list and swap, the `Hardin*` keys of Player.ini, and the original class
    (`OriginalClass`) it records. That class names the base template, which
    gives the root class in UserInfo / CharInfo and the collision box;
    `//setclass` on the base class forgets it. `PlayerClass` 190 and 191
    were missing from `class_names`. F94.
  - **Moved on:** `RequestCallToChangeClass` (ex 0xA1) has one listener,
    the MemoryOfDisaster instance, and came with it (R17). Q10385 and
    Q10472, which open Raina without the config switches, are ported.
    The alchemy system behind the alchemists came with R21. **R1 is done.**
  - **Interlude leftover to remove:** the clan's PLEDGE learn through
    `RequestAcquireSkill` and the village master's `learn_clan_skills`.
    Salvation has neither (its switch has no PLEDGE arm).
- **R2. Ability tree, done 2026-12-14.** `skills/ability.rs`: the points (a
  level past 84 each, spent per base / dual class), `RequestAcquireAbilityList`
  with its row and prerequisite checks and Java's 300 ms
  `AbilityLearnRequest`, `RequestAbilityList`, `RequestResetAbilityPoint` (for
  `AbilityPointsResetSP`), `RequestChangeAbilityPoint` (a no-op in Java too),
  the window open/close packets, the used points in UserInfo / CharInfo, the
  login and class-switch count check, and the community board delevel's
  `DelevelRemoveAbilities` (with its "Your level is set to" line, which was
  missing). `MaximumPlayerLevel`'s defaults were Interlude's 80; Java's is 99.
  F95. Q10811's points listener and Q10556 / Q10557's resets came with their
  quests (R16).
- **R3. Equipped-item skills, the rest.**
  - **Done 2026-12-14:**
    - The `ON_CRITICAL_SKILL` and `ON_MAGIC_SKILL` weapon procs
      (`item_skills::apply_conditional_skills`): on a critical auto-attack
      hit, after the option procs, and on each live target of a finished
      non-static skill, before them.
    - The unequip listener's stop of running toggles whose GENERAL
      conditions fail.
    - The equip's `giveSkillsToOwner`, so over-grade gear keeps its passives.
      An earlier test said the opposite.
    - The shield-block message now has its "excellent" variant for a
      perfect block; the port sent "succeeded" for both (Interlude).
    - Rune items' passives held from the bag (158 runes): `Inventory`
      notes every bag change, and a per-tick sweep (the item audit's
      pattern) re-derives the rune grants, giving back the worn items'
      passives as `applyItemSkills` does. Enter-world grants them before the
      skill list. **R3 is done.**
- **R4. Combat gaps from S7, done 2026-12-14.**
  - `isHpBlocked` is `isInvul() || HP_BLOCK` at every gate. A DoT tick goes
    through GM invul, as in Java. A summon whose owner is spawn-protected is
    blocked at the same gate, after the damage events, not before them.
  - `PlayerTeleportProtection` is wired: a teleport arms it (not in an
    Olympiad match), it is real invulnerability, and the first action ends it
    with "Teleport spawn protection ended." outside a peace zone. It ships at 0.
  - The owner line `Summon` and `Doppelganger` add to the three-argument
    `reduceCurrentHp` (`DamageHit.overload`): zone damage, Transfer Pain,
    counters, Open Chest.
  - `DamOverTime.onStart`'s burst rolls its own crit per effect, skips
    toggles and lands as `reduceCurrentHp(isDOT, critical)`: no `doAttack`
    multipliers, counter, reflect or overhit.
  - `ExMagicAttackInfo` OVERHIT with the over-hit message. A summon's
    over-hit now counts for its owner (`asPlayer()`). RESISTED and
    CRITICAL_HEAL were already sent.
  - The revive and clan-hall/castle exp restores go through `addExp`: the
    level comes back, karma is worked off. `canGainExp` (`gainExp="false"`
    on access levels -1 and 20–50) now gates every exp gain.
  - One tick chain per buff (`TickChains`): a DoT or `GetMomentum` buff
    landed again, or a toggle switched off and on, within one period no
    longer runs two chains.
  - LUCKY drops: the 2,333 `<lucky>` lists (Fortune Pockets) are read into
    the death list and roll their chance, then `tryLuck`, with no rates.
    Both ungrouped lists are now sorted by chance, high to low, as Java's
    `NpcData` does; the occurrence cap keeps the first lines that drop.
  - Done with R22: the Olympiad damage tally and `cleanEffects`.
- **R5. Adventurers' Guide and Black Judge, done 2026-12-14**
  (`scripts/ai/others/adventurers_guide.rs`, `scripts/ai/others/black_judge.rs`): the guides'
  buff sets (melodies and sonatas, the chosen harmony, Blessing of
  Protection under 40 in a first class; nothing past 94) as NPC trigger
  casts, and both NPCs' "weaken" service through
  `shilens_breath::set_level`. F96.
- **R6. Elemental attributes, done 2026-12-14.**
  - Items carry attributes (`model/attributes.rs`, insertion-ordered as
    Java's `LinkedHashMap`), and templates read `element_enabled` and their
    own `*Power`/`*Res` values. `item_elementals` is loaded and stored with
    every container, not only the character's inventory: clan warehouse,
    mail, offline-trade stock and freight now keep their extras too.
  - A moved item keeps its extras (enchant, augment, soul crystals,
    appearance, attributes) through warehouse, freight, trade, both private
    stores, mail and the ground. Before this the moved instance was a fresh
    one at its new home.
  - Stats: the worn gear's attack and defence values feed
    `AttributeFinalizer`, the weapon's element is the attack element, a
    servitor uses its owner's. `UserInfo`, `GMViewCharacterInfo`, the item
    block's `ELEMENTAL_ATTRIBUTE` mask and multisell's carry-over write the
    real values.
  - `AttributeSystem.ini`, `ElementalAttributeData.xml`, the
    `EnchantAttribute` and `ChangeAttributeCrystal` handlers, the stone
    window and its per-stone rolls, the `ReleaseAttribute` removal window and
    `RequestExRemoveItemAttribute`, the change crystal's four packets,
    `//setl*` and `ConvertItem`'s carry-over (`game_loop/items/attributes.rs`).
  - `EnchantItemAttributeRequest` is an item request. `has_item_request`
    (enchant, attribute, shape-shift) replaced the enchant-only checks at
    every gate the port had. F97–F102.
  - Q10579's `ON_ITEM_ATTRIBUTE_ADD` listener comes with the quest (R16); its
    practice item's stone rule (48168 takes only 48169) is in place.
- [x] **R7. Mentoring.** Done 2026-12-14.
  - `MentorManager` is `World::mentoring` (`model/mentoring.rs`): the
    `character_mentees` bonds and, for an offline side, the name, class and
    level Java's `Mentee` reads from `characters`, loaded at boot
    (`MenteesLoaded`). `InsertMentee`/`DeleteMentee` write the rows.
  - The five client packets (ex 0xB4–0xB8), `ExMentorList`, `ExMentorAdd` and
    `ListMenteeWaiting`, and the listener half of `ai/others/MentorGuide`:
    the bond's buffs, skills and mail, login and logout, the 5-minute
    `REMOVE_BUFFS` timer (its own scheduled task), level rewards from
    `config/MentorCoins.xml`, graduation on level 86 or awakening, and both
    cancels with their `Player.ini` penalties (`game_loop/social/mentoring.rs`).
    The NPC half (33587's pages and the certificate exchange) is
    `scripts/ai/others/mentor_guide.rs`.
  - The profession-change listeners (MentorGuide's and ClanMaster's) now
    also run on a subclass switch, which goes through `setClassTemplate` in
    Java too.
  - Skills: `isMentoring` is parsed; those buffs are not saved, and the
    mentoring skills 9376–9379 are neither saved nor banked with a subclass.
    `TargetMyMentee` and the `MY_MENTOR` target are live.
  - Masks: the whisper mask now carries clan 0x02, mentor 0x04, alliance
    0x08 and GM 0x10, and the trade mask mentor 0x04.
  - Character deletion refuses a mentor, a mentee, mail in flight and clan
    members, as `markToDeleteChar` means to (the commission refusal came with
    R9).
  - F103–F111.
- [x] **R8. Compound (new enchant).** Done 2026-12-14.
  `data/CombinationItems.xml` (855 pairs) is `GameData::combination_items`;
  the seven `RequestNewEnchant*` packets (ex 0xF4–0xFA) and the twelve
  `ExEnchant*` replies run over a `CompoundRequest` component, which is an
  item request in `has_item_request` (`game_loop/items/compound.rs`). F112.
- [x] **R9. Commission (auction house).** Done 2026-12-14.
  - `ItemCommissionManager` is `World.commission`
    (`model/commission.rs`), loaded at boot from `commission_items` and its
    `items` rows at `loc = COMMISSION`. Each listing's expiry is a scheduled
    task; a listing that ran out while the server was down expires at boot.
  - The nine `RequestCommission*` packets (ex 0x98–0xA0) and the nine
    `ExResponseCommission*`/`ExShow`/`ExCloseCommission` replies are in
    `game_loop/commerce/commission.rs`, with the manager's `show_commission`
    bypass. Item templates carry `commissionItemType` for the search tree.
  - A sale or an expiry mails the seller. The `messages` columns `itemId`,
    `enchantLvl` and `elementals` are written and read, and the mail
    packets carry the commission blocks. `ExReplyReceivedPost` now writes
    the letter's real type; it wrote `REGULAR` for every letter.
  - `Quest.ownsAtLeastOneItem` is ported (inventory, warehouse, pet, mail,
    listings) and Raina and Hardin use it; they counted the inventory only.
  - Monsters may attack a commission manager, and a character with a
    listing cannot be deleted (F115).
  - Port bugs fixed along the way:
    - The character save deleted every `items` row its owner had, and the
      load restored every one into the inventory. A player letter's
      attachments, which stay under the sender, were lost at the sender's
      next save. Both now leave `MAIL` and `COMMISSION` rows alone.
    - An attachment that kept its object id failed to insert over the
      sender's old `INVENTORY` row; it is now upserted.
    - System letters (birthday, Mentor Guide) never had their expiry
      scheduled until a restart. Every letter now goes through one
      `mail::deliver`, Java's `MailManager.sendMessage`.
  - F113–F115.
- [x] **R10. Daily missions, the other 9 handlers.** Boss, CeremonyOfChaos,
  Fishing, JoinClan, LoginMonth, LoginWeekend, Olympiad, Quest and Siege.
  Done 2026-12-14:
  - All ten handler names load, with the `maxLevel` and `winOnly` params.
    Each handler's `isAvailable`, `getProgress` and event are in
    `clans/mission.rs`; the claim and the window serve them all.
  - Events: an instanced raid kill (party or channel members in
    `AltPartyRange`), a fish landed with bait spent, an Olympiad win or
    draw, a `DAILY` quest exit, a siege start (attacker, defender and owner
    clans), clan join and clan founding, and login.
  - `QuestState.exitQuest(QuestType)`, `setRestartTime` and
    `isNowAvailable` are ported, for the daily quests R16 brings.
  - `Clan.addClanMember` now sends `ExPledgeMissionRewardCount` and
    `ExPledgeMissionInfo` to the new member.
  - The Ceremony of Chaos raises its event since R21, the Olympiad's
    crash and tie raise the event since R22.
  - F116–F119.
- [x] **R11. Training camp.** `TrainingCamp.ini` is enabled. `ai/others/TrainingCamp`
  and `NotifyTrainingRoomEnd`. Done 2026-12-14:
  - `TrainingCamp.ini` is read; the experience table carries `trainingRate`.
  - The recruiter (4378) script: the entry checks, `enter`, the report,
    `calculate`, the `finish` timer and the login resume.
    `game_loop/character/training_camp.rs` holds the `TrainingHolder`, the
    hold at the camp, the release, `NotifyTrainingRoomEnd` (ex 0xF3),
    `ExTrainingZone_Admission`/`_Leaving` and the daily reset.
  - A character in the camp is saved where it entered from, as Java saves
    `_lastLoc`.
  - Account variables (`account_gsdata`) are now loaded whole with the
    characters and held per character, with set/remove/remove-for-all;
    only `PRIME_POINTS` was read before. The player bundle now spawns them.
  - `Player.disableAutoShotsAll` is ported.
  - F120–F121.
- [x] **R12. Smaller client packets.** Done 2026-12-14:
  - No-ops, as in Java: `RequestGetBossRecord`, `RequestPVPMatchRecord`,
    `RequestRaidServerInfo`, `RequestExFishRanking`, `RequestExChangeName`,
    `RequestPledgeExtendedInfo` and the three pledge-war replies (F122).
  - `RequestWriteHeroWords` (hero, at most 300 characters, saved to
    `heroes.message`).
  - Titles: `RequestChangeNicknameColor` with the `NicknameColor` item (Color
    Title, 13021) and `RequestResetNickname`. The title and its color are now
    saved and loaded (`characters.title`, `title_color`).
  - Friends: `RequestExFriendListExtended`, `RequestFriendDetailInfo` /
    `BlockDetailInfo` (an offline character through the DB) and
    `RequestUpdateFriendMemo` / `BlockMemo` (`character_friends.memo`, loaded
    at login). F123, F124.
  - The mail contact list (0x81–0x83, `character_contacts`).
  - `RequestPartyMatchingHistory` with the server-wide history
    (`party_matching_history`, the newest 100). F125.
  - `RequestInzoneWaitingTime`, `RequestAllAgitInfo` (F126),
    `RequestItemAuctionStatus`, `RequestTargetActionMenu`,
    `RequestRaidBossSpawnInfo`, `RequestAddExpandQuestAlarm`.
  - Crystallization: `RequestCrystallizeEstimate` / `ItemCancel` and a
    faithful `RequestCrystallizeItem`. `ItemCrystallizationData`
    (`CrystallizableItems.xml` plus the generated per-grade extras), the
    enchant crystal bonus, and Java's grade gate (R needs level 6; R
    crystals are 17371).
  - `RequestClanAskJoinByName`.
  - Couple socials (actions 16–18) and `AnswerCoupleAction`. The ask waits
    for the requester's arrival or cast end, as Java's `NextAction` does.
  - `RequestDivideAdenaStart` / `Cancel` / `RequestDivideAdena`.
  - The Dimensional Merchant (32478): the premium-item mailbox
    (`character_premium_items`, `RequestWithDrawPremiumItem`,
    `ExGetPremiumItemList`) and the minion coupon trades.
  - `RequestChangePetName`: the name check runs in the DB; the name is shown
    in `PetInfo`/`SummonInfo` and saved at once; the collar's named flag
    (`customType2`) follows it. An unnamed pet now saves a NULL name, as Java
    does; the port used to save the template name. F127.
  - `RequestSeedPhase` moved to R17: it needs the Gracia seeds state.
  - Left for R12a: Java's item lock (`isProcessingItem`).
- [x] **R12a. Item locks.** Done 2026-12-14:
  - `game_loop/items/item_lock.rs`: `isProcessingItem` over the five item
    requests (the adena split's adena, the enchant's scroll/item/support,
    the attribute stone, the two compound slots, the appearance stone and
    borrowed item once both are set), `removeRequestsThatProcessesItem`,
    `checkItemManipulation`, `validateItemManipulation`, and
    `Item.isAvailable` (moved from the commission module, now with the
    lock).
  - The inventory notes each item that leaves it whole; the requests using
    it are dropped after each of the owner's packets and in a per-tick sweep
    (Java's `PlayerInventory.removeItem`).
  - `checkItemManipulation` now runs where Java runs it: sell, deposit,
    freight, mail attachments, both private-store directions, giving to a
    pet and paying a recipe shop. `validateItemManipulation` runs on drop
    and add-trade-item.
  - `isAvailable` now builds the mail, freight, deposit, trade, and
    private-store manage lists. The deposit list also gained
    `isDepositable`, and the trade list no longer shows quest items to an
    exempt GM.
  - The drop handler's head now follows Java's order and messages, including
    the augmented-item one (SM 2011); a non-stackable count over 1 punishes.
- [x] **R12b. Item-moving handlers re-ported.** R12a found these handlers ported
  from an older chronicle; each is re-ported against Salvation's Java, with
  the R23 `hasItemRequest` gates that fall in them. Done 2026-12-14:
  - [x] `RequestDropItem`'s tail: the spawn-protection (`isInvul`) refusal,
    the access level (`helpers::allows_transaction`, the new home of
    `AccessLevel.allowTransaction`), `isProcessingTransaction`, the cast
    consuming the item, and the GM warning for a million-adena drop
    (`punishment::broadcast_message_to_gms`). `canManipulateWithItemId` is
    always true here (only unreachable transforms block items).
  - [x] `RequestSendPost`: the read that never drops the packet (a bad
    attachment list sends the mail bare), the access level, the inventory
    block, `hasItemRequest`, the `MaxAdena` cap, the jail refusal, an offline
    GM addressee (`World.char_access_levels`, Java's
    `CharInfoTable._accessLevels`; `helpers::is_gm` now answers offline),
    `SendMail` flood charged last with its message, `Item.isTradeable` for
    attachments (257 tradable quest items may be mailed), and the multisell
    reset. `CharacterConfig::max_item_in_packet` is Java's
    `MAX_ITEM_IN_PACKET`.
  - [x] `RequestPostAttachment` / `Cancel` / `Reject`: the access level,
    `hasItemRequest`, the weight check, the refreshed inbox, an offline
    sender's COD payment as an `INVENTORY` row (`DbCommand::StoreOfflineItems`,
    was a "Payment received" mail), and the returned mail's chime.
  - [x] `SendWareHouseDepositList` / `WithDrawList`: the flood message, an
    open warehouse, the keeper in reach (`Npc.canInteract` now ported whole:
    casting, dead, store mode, instance), the access level, karma, the
    30-adena fee (F128), `isDepositable`/`isAvailable` per line, the clan
    leader message, the weight check, and no re-opened window.
  - [x] `RequestBuyItem` / `RequestSellItem` / `RequestRefundItem`: the
    flood messages (charged in the handler, not at dispatch), the malformed
    list answered with `ActionFailed`, karma, the GM and community-board
    (list 423) paths with no merchant, `instanceof Merchant` covering its
    subclasses (pet manager, teleporter, fort logistics and manager), the
    buy list and its NPC for sell and refund, the out-of-pocket limit that
    stops a sale unpaid, the augmented item by `AltAllowAugmentTrade`, the
    success tail on every sale, and refund's punished bad or duplicate
    index, weight and slot checks. SM 4358 is now
    `THE_TRADE_WAS_SUCCESSFUL`, Salvation's name. `MaxAdena` is read from
    the config in the shop, manor, store and hall-auction checks (three
    hard-coded it, two as 99,999,999,999).
  - [x] `RequestPrivateStoreBuy` / `Sell`: the malformed list, the event
    registration (`Player::is_registered_on_event`, both flags, now also
    read by sell buffs, block checker, TvT and the training camp), the
    flood messages, range and instance, the access level,
    `TradeList.privateStoreBuy` / `privateStoreSell` with the store lock
    (`locked` on both store components), the price match and clamp, the
    weight and slot checks (F129), the buy store's 1-based slot, the
    purchase messages and `ExPrivateStoreSellingResult` /
    `BuyingResult`, and a sold-out store going to `NONE` without the
    title packet or a re-opened window.
  - [x] `RequestGiveItemToPet` / `GetItemFromPet`: the flood messages,
    `hasItemRequest`, karma, store mode, the augmented item,
    `YOUR_PET_CANNOT_CARRY_THIS_ITEM` (hero, drop, destroy and trade flags;
    another pet's collar may now be given), a dead pet, the pet's slot and
    weight checks, a worn item taken off first on either side, and moving
    the instance by object id (the port moved by item id, losing enchant and
    the rest); F131.
  - [x] `Hero.computeNewHeroes`: an online old hero's hero items are taken
    off and destroyed (F132), and `deleteItemsInDb` runs as
    `DbCommand::DeleteHeroItems` with Java's item-id list.
  Trade moved to R12c, which it depends on.
- [x] **R12c. Java's transaction-request state, then trade.** Java keeps
  three request mechanisms: `_requests` (party, clan and alliance invites,
  with a timeout task), and `_activeRequester` on the target plus
  `_requestExpireTime` on the requester (trade, friend, duel, command
  channel, party room), expiring lazily after 15 s. The port had folded all
  three into `PendingRequest`. Done 2026-12-15:
  - [x] `Player.active_requester` / `request_expire_tick` (transient) and
    `character::requests`: `getActiveRequester` with its lazy clear,
    `isProcessingRequest`, `isProcessingTransaction` (replacing
    `crafting::is_processing_transaction`, which missed the requester's
    15 s), `isRequestExpired`, `onTransactionRequest` / `Response`.
    `blockRequest` only serves the unported fake-player branches.
    `PendingRequest` now covers party, clan and alliance invites only;
    `PendingTrade` and `PendingDuel` are gone.
  - [x] Trade: `TradeRequest` in Java's order (access level, both bot
    penalties, surrounding region and instance, Olympiad, karma, jail, store
    mode, the two busy messages, refusal mode, block list, 150 range);
    `AnswerTradeRequest` (access level, the expired request, `TradeDone(0)`
    and "not online" without a requester); `AddTradeItem` (count, the
    partner's list, a confirmed side, access level, `validateItemManipulation`,
    `TradeList.addItem`'s silent refusals and the unconfirm); `TradeDone`
    (flood message in the handler, a locked list, item requests, access
    level, instance, 150 range) and `confirm` / `validate` / `doExchange`
    (both locked, weight then slots to both sides, `TransferItems` stopping
    at the first failed line, item lists, `TradeDone(1)` and "Your trade was
    successful"). Cancel tells both sides who cancelled. `TradeOtherDone`
    replaces the port's own-OK echo, which Java never sends.
  - [x] Duel: `RequestDuelStart` / `AnswerStart` on the request state, with
    the target's "has challenged you" messages, the party-duel SMs, the
    answer's `partyDuel` field, the -1 automatic refusal, the in-duel checks
    on accept, `DuelManager.addDuel`'s PvP-flag cancel, and
    `cancelActiveTrade` for party duellists at the start.
  - [x] Friend invite (hidden target, Olympiad, event, busy friend), party
    room invite and answer (the inviter's room at answer time), command
    channel ask and accept moved onto the request state.
  - [x] `RequestJoinParty`'s guards in Java's order: offline mode, party
    bans, events (`AllowPartyInSameEvent`, new config), block list, cursed
    weapon, jail, Olympiad, both `isProcessingRequest` checks and the
    leader message.
  - [x] Readers: `Action`, `AttackRequest`'s force attack, auto shots,
    social actions, ability reset, attribute enchant (cancels the trade),
    the appearance and compound windows (`isProcessingRequest` too), and
    logout (`deleteMe` drops the request and cancels the trade).
    `UseItem` and pickup refuse with "You cannot pick up or use items while
    trading".
  - The war replies stay unanswered (F122).
  - Known gap: a friend request accepted after the requester logged out adds
    nothing (Java writes the pair for the departed requester).
- [x] **R12d. Private store setup re-ported.** The port's store opening had
  drifted from Java as a whole. Done 2026-12-15:
  - [x] The `PrivateStore` user action: `canOpenPrivateStore` (the callers
    send the no-store-zone message, then `ActionFailed`), a store of the
    same kind closed (a sell list cleared), the owner stood up, and the
    `SELL_MANAGE` / `BUY_MANAGE` types with their windows; option 5 closes
    any store and opens the workshop window. `RequestPrivateStoreManageSell`
    opens nothing (Java answers only a dead or Olympiad player, with
    `ActionFailed`); `RequestPrivateStoreManageBuy` is `tryOpenPrivateBuyStore`.
  - [x] `SetPrivateStoreListSell` / `Buy`: the malformed list (the 20-byte
    batch check, `MAX_ITEM_IN_PACKET`, an unknown item id for buy) resets
    the store type, with `INCORRECT_ITEM_COUNT` for sell; the access level;
    combat stance or duel, and the no-store zone, with the manage windows
    re-sent; the slot limit; the sell side's out-of-pocket limit as a
    message (the port punished); `TradeList.addItem` / `addItemByItemId`'s
    silent skips (F130 keeps the owner's unworn items); the buy list
    cleared before the slot check and every line counted toward the price;
    an empty list still opening; and `sitDown`.
  - [x] Store limits are `MaxPvtStore*Slots` plus the `TRADE_SELL` /
    `TRADE_BUY` stat, in the handlers and `ExStorageMaxCount` (the sell side
    had hard-coded bases, the buy side ignored the stat).
  - [x] The lists persist as Java's `TradeList`s do: quitting, a hit taken
    in store mode, and a sold-out store keep the list and title. The quits
    and the hit are Java's type NONE, stand up and `broadcastUserInfo` (the
    port removed the list and sent an empty title). A hit closes the store
    whether or not the owner is seated, as `PlayerStatus.reduceHp` does.
- [x] **R12e. Augment and UseItem gates.** Found during R12c. Done 2026-12-15:
  - [x] The six augment packets run Java's whole `isValid` chain: the
    player's state (store, trade, dead, paralyzed, fishing, sitting, each with
    its message; the cursed weapon, an enchant or attribute window and a
    pending transaction silently), then the item (augmented, hero, shadow,
    common, etc, time-limited, PvP under `AltAllowAugmentPvPItems`, the
    blacklist), then the life stone and gemstones in the bag. Armor is
    augmentable, as in Java (the port took weapons only).
  - [x] The per-packet messages: `ONCE_AN_ITEM_IS_AUGMENTED…`,
    `GEMSTONE_QUANTITY_IS_INCORRECT`, `AUGMENTATION_FAILED_DUE_TO_…`, the
    PvP check on the cancel confirm. A stone with no variation fails without
    a message.
  - [x] `RequestRefine` and `RequestRefineCancel` take a worn item off first;
    cancel charges through `reduceAdena(…, true)` (F133).
  - [x] `ExPutCommissionResultForVariationMake` wrote `1` where Java writes
    `0`.
  - [x] `UseItem` in Java's order: the jail message, trade, store mode with
    `ActionFailed`, the GM's click on another player's item (`//use_item`,
    now ported), quest items with a `default_action` (Java's `NONE` is now
    its own `ActionType`), the silent block/control/alike-dead refusal (the
    port sent `ActionFailed`), dead, conditions, fishing (6535-6540 still
    usable), karma and a teleport skill, then `onActionRequest` (the
    dispatcher ran it before every gate). The equip gates: formal wear and
    hands under a cursed weapon, a blocked slot, mounted or disarmed, and
    the talisman, brooch-jewel and agathion slots.
  - [x] `AltKarmaPlayerCanTeleport` was loaded and never read; `useMagic`
    and `UseItem` read it now. The reagent check at cast start compares
    with `NONE` exactly.
  - Left for R12f: item reuse. Left for R12g: `canManipulateWithItemId`.
    Left for R20: the fortress combat flag checks.
- [x] **R12f. Item reuse timers.** Found during R12e: Java keeps an
  item-keyed reuse map that the port never had (1 775 items carry
  `reuse_delay`, 143 a `shared_reuse_group`). Done:
  - [x] `reuse_delay`/`shared_reuse_group` on the template; item shortcuts
    carry the group (etc items only on restore, as Java).
  - [x] `ItemReuses` component and `items/item_reuse.rs`: `UseItem`'s item
    then group check (the hour/minute/second message and
    `ExUseSharedGroupItem`), the stamp and group packet after a successful
    handler. `use_etc_item` now answers like `onItemUse`: ItemSkills,
    ExtractableItems, RollingDice and SummonItems as Java (false on their
    refusals), the rest true. RollingDice gained its olympiad refusal.
  - [x] `ItemSkillsTemplate.checkReuse(item)` at the head of the item-skill
    use.
  - [x] `AutoUseTaskManager`'s supply loop skips a cooling item and stamps
    after use, without the group packet; the auto-potion task does neither,
    as Java.
  - [x] `RequestPetUseItem`: the alike-dead/dead-pet refusal
    (`S1_CANNOT_BE_USED…`), the silent pet reuse check, the stamp (F134);
    player-only handlers answer `YOUR_PET_CANNOT_CARRY_THIS_ITEM`.
  - [x] `character_item_reuse_save`: stored with the character (replace all),
    restored with the warehouse fallback and the 10 ms floor; the group
    packets at enter-world (F135). Census entry removed.
  - [x] `DailyResetManager.resetDailySkills` (2510, 22180) and
    `resetDailyItems` (47387, which `ExtractableItems` now keeps).
- [x] **R12g. Transformation item lists.** Found during R12e. Done:
  - [x] `<items>` parsed per gender; `apply_transform_state` sets the
    whitelist, then the blacklist (which replaces it, as in Java), and the
    revert clears it. The block lives on `Inventory`, like Java's
    `PlayerInventory`, and is not stored.
  - [x] `canManipulateWithItemId` at `UseItem` (with the dead check),
    `RequestDropItem`, `RequestDestroyItem`, `RequestCrystallizeItem` and
    `RequestCrystallizeEstimate`, `RequestUnEquipItem`, `RequestAutoSoulShot`
    (enable), both `TradeList.addItem` ports, and the
    `getAvailableItems(allowAdena, …)` lists (trade start, warehouse deposit,
    freight, mail, commission) through `item_lock::in_available_items`.
  - [x] `ItemList`/`ExQuestItemList` write the block.
  - [x] `RequestUnEquipItem`'s other gates: mid-attack/mid-cast
    (`YOU_CANNOT_CHANGE_WEAPONS_DURING_AN_ATTACK`), blocked/alike-dead,
    force-equip for non-GMs. `isForceEquip` is parsed; the mount's
    `disarmWeapons` refuses a force-equip weapon too.
  - Left for R20: the combat-flag checks in unequip and disarm. Not ported:
    the CtF event's `blockAllItems` (the event is not ported).
- [x] **R12h. Pet item skills.** Found during R12f. Done:
  - [x] `servitor/pet_items.rs`: `ItemSkillsTemplate.onItemUse` with the pet
    as the user: the tradable refusal (`YOUR_PET_CANNOT_CARRY_THIS_ITEM`),
    the silent item and skill reuse checks, the skill conditions against
    the pet's target, the casting check (potions, elixirs and scrolls go
    through it), `YOUR_PET_USES_S1` to the owner, the immediate effect or
    the pet's own cast, the skill stamp, `checkConsume` from the pet's bag.
    Then the item stamp (F134), `PetItemList` and the status update.
  - [x] Handlers split as in Java: `ItemSkills` (refused in an Olympiad
    match, for a pet by its owner's), `ItemSkillsTemplate` (items
    10410/10411, no guard), `Elixir` (refused to pets). The port had
    collapsed all three, so players could use item skills in a match.
  - [x] `EXTRACT_ITEM` (`Restoration`/`RestorationRandom`) item skills stop
    the use when the bag is past 80 %, with Java's message 7452, which
    `ExtractableItems` now sends too (it sent `YOUR_INVENTORY_IS_FULL`).
  - [x] `EtcItemType::Scroll` parsed (`isScroll`).
- [x] **R12i. RequestDestroyItem in Java's order.** Done:
  - [x] A count below 1 gets message 163 (below 0 also punishes); the
    Transaction flood check runs after it, in the handler, with its own
    text ("You are destroying items too fast."), so the opcode left the
    dispatch table.
  - [x] Store owner or trade in progress (1065), an open enchant window
    (4148), the item the current cast consumes (98).
  - [x] A GM's object id from another player's bag goes through
    `admin_delete_item`; a player's gets 98.
  - [x] `DestroyAllItems` off: an undestroyable item is refused unless the
    destroyer is a GM, and a cursed weapon always is; a hero weapon gets
    1845. A non-stackable count above 1 is punished.
  - [x] A collar whose pet is out or ridden is refused (557). The port
    had unsummoned the pet and destroyed the collar. Any other collar
    still takes its pet row with it.
  - [x] A worn item comes off first with its message (417 or 1064, the
    enchant level). The result is sent as "disappeared" (301 with the
    count, else 1818), which the port never sent.
- **R13. NPC services from `ai/others`** (no name match). About 6,700
  lines of Java across 33 scripts, split by what each needs.
  - [x] **R13a. Dialogs, teleports and exchanges on existing hooks.**
    DelusionTeleport (no spawn sets `Level`, so every return is to Rune, as
    in Java), TeleportToFantasy, AdenReconstructorManager, Proclaimer (new
    `npc_say_typed_to_player` for its whisper), BlackMarketeerOfMammon,
    NornilTeleportDevice, StarStones (the skill-see hook now carries the
    skill level), ClanTrader (`BloodAlliancePoints`, `BloodOathPoints`,
    `KnightsEpaulettePoints` added to Feature config; `CL_MEMBER_FAME`),
    FameManager. Tests in `ai_others_tests.rs`.
  - [x] **R13b. Scripts that need new hooks.** Two hooks added to the
    script framework: `on_npc_hate` (asked in the aggressive mob's aggro
    scan before it hates a player) and `on_summon_spawn` (servitors and
    pets, with timers). `spawn_summoned_npc_at` attaches the summoner
    before the spawn scripts run, as Java's `setSummoner` before `spawnMe`
    (the totems and plain summons use it). New `QuestCtx::visible_players`.
    Ported: ClanFlag, GateOfUnlimitedSummoning, TreeOfLife, DivineBeast
    (`servitor_npcs.rs`), AltarOfEvil, SummonPc, CrimsonHatuOtis,
    PrisonGuards (`combat_npcs.rs`).
    - Found on the way: `onSpellFinished` fired at the end of the cool
      phase, and never for a skill without a cool time. It now fires in
      `finishSkill`'s place, right after the effects, as in Java.
    - The Rifter casts its pull where it stands; Java's
      `addSkillCastDesire` would walk it into the 600 cast range first.
      The port has no cast-desire intention for script casts yet.
  - [x] **R13c. Larger services.**
    - ManorManager: greeting and help pages, and its side of the
      `manor_menu_select` bypass (seed shop `BuyListSeed`, crop sale
      `ExShowSellCropList`, harvester buylist, `ExShowProcureCropDetail`).
      The chamberlain's side gained Java's owner and maintenance checks,
      and both now send no next-period list before the manor is approved.
    - NameChangeTicket, with the `Bypass` item handler, the `item_` bypass
      and one shared rename (`character::rename`) that `//changename` uses
      too. The character save now writes `char_name`, so a rename survives
      a relog. F137–F139 came from this batch.
    - WarriorFishingBlock, HermuncusMinion, WeaverOlf, TersisHerald.
    - ProvisionalHalls: lease, entry and exit, the weekly reset timer
      re-armed at boot from its global variable, and the hall's functions
      dropped when the lease ends.
    - AdventureGuildsman (F140–F142) and CastleCourtMagician (F143). The
      magician's `squadSkill` answers "no other skills to learn", as Java
      does with no sub-pledge tree in this datapack.
    - NpcBuffers (F144–F147).
    - Minigame (F148–F152), with `Npc.setAutoAttackable` and
      `disableCoreAI` as the `AutoAttackableNpc` and `CoreAiDisabled`
      markers.
    - EnergySeeds moved to R17's Gracia seeds sub-slice: its spawns, the
      zone kick and the door open/close all follow `GraciaSeedsManager`'s
      Seed of Destruction state.
    - LaVieEnRose went with R13d.
  - [x] **R13d. Beauty Shop.** `data::beauty_shop` (F153),
    `character::beauty_shop` with `RequestShowBeautyList`,
    `RequestRegistBeauty` (F154), `RequestShowResetShopList` and
    `NotifyExitBeautyShop`, the five server packets, `ExBeautyItemList` at
    enter-world, and the `visualHairId`/`visualHairColorId`/`visualFaceId`
    variables drawn by UserInfo and CharInfo. LaVieEnRose opens the shop.
  - SupportUnitCaptain waits with fortresses too: every page turns on
    the fort's owner clan.
  - CastleAmbassador and Ballista wait with fortresses (D7): one reads
    and sets the fort's state, the other pays out only during a fort
    siege, and the port has no fortress model.
  (HealerTrainer came with R1c.)
- **R14. Handlers with no name match.** Item handlers BlessedSoulShots,
  CharmOfCourage, FatedSupportBox, PaulinasSupportBox, SpecialXMas, EventItem,
  Harvester. `features/SkillTransfer`. `village_master/ProofOfCourage` and
  `ProofOfJustice`. The NPC `handlers/conditions` (CategoryType, NpcLevel,
  PlayerLevel). Admin commands AdminAugment, AdminCamera, AdminEvents,
  AdminFightCalculator, AdminGoto, AdminHelp, AdminOlympiad, AdminRegions,
  AdminZoneBuild. Voiced commands CastleHandler, ClanHandler, ExperienceGain.
  Spot checks found several of these ported under other names, so each is
  checked first.
  - [x] **R14a. Items, scripts, voiced.**
    - Item handlers CharmOfCourage, FatedSupportBox, PaulinasSupportBox
      (F155, F156), Harvester, SpecialXMas, plus Maps and Calculator, two
      more handler names the datapack uses that had no port. The charm is
      the `CharmOfCourage` marker, drawn as bit 0x04 of `EtcStatusUpdate`;
      a death spends it, and a death in a siege first offers the charm's
      resurrection dialog. Every `EtcStatusUpdate` now goes through
      `helpers::send_etc_status_update`, so the weight and grade-penalty
      refreshes carry the chat-ban and charm bits too.
    - BlessedSoulShots and EventItem are registered in Java but no item
      in this datapack names them; ChangeCharacterNameItem (23623) has no
      Java handler at all. Nothing to port.
    - `features/SkillTransfer` as `character::skill_transfer` (F157): the
      Holy Pomanders on reaching Cardinal, Eva's Saint or Shillien Saint,
      taken back with the class, and the login count check under
      `SkillCheckEnable`.
    - ProofOfCourage and ProofOfJustice (multisells 717, 718).
    - The NPC `handlers/conditions`: Java registers the factories but
      nothing ever asks `ConditionHandler` for one. Dead in Java, nothing
      to port.
    - ExperienceGain: `.expoff` / `.expon`, the `EXPOFF` variable and the
      login notice. `addExpAndSp` now sends Java's three messages (SP only,
      XP only, both).
    - CastleHandler and ClanHandler are commented out of Java's
      `MasterHandler`, so never registered. Not ported.
  - [x] **R14b. Admin commands.**
    - `//goto` with Java's 118-name location table (F161), `//help`,
      `//commands` and `//instancezones` (F159). `AdminData` now keeps
      each command's description and the file order, and `InstanceData`
      keeps the `InstanceNames.xml` list in order.
    - `//augment` (F158), `//cam`, `//camex` and `//cam3` (F160), and
      `//region` with its nine aliases.
    - `ExServerPrimitive` can carry points as well as lines.
    - `//event_*`: the per-event menu, Java's start and stop lines, and
      `//event_bypass`. TvT's `eventBypass` is a bare `return false` in
      Java. Java's other custom events (CtF, Deathmatch, Elpies, Rabbits,
      Race) are not ported, so the menu lists TvT alone.
    - `//olympiad_game` and the add, remove and set points commands (F163,
      F164).
    - `//zone_build`: draw mode is `AdminTeleportType::ZonePoint`, the
      points are the `ZoneBuilder` component, and the save dialog takes its
      place in the `DlgAnswer` chain ahead of the admin confirm (F162). The
      saved file has Java's shape; the port's zone loader reads a fixed
      list of files, so a saved zone has to be merged into one of those.
    - `//fight_calculator` and `//fcs` (F165). This took three small
      extractions: `combat::attack::roll_landed_hit` (the shield, crit and
      damage half of a swing), `npc::detached_npc` (Java's
      `new Monster(template)`: an entity that is never registered or
      announced), and `stats::regen::hp_regen_rate`, backed by the
      `npc_regen` and `player_hp_regen` pieces the regen ticks now share.
- [x] **R15. Salvation's ferries.**
  - `BoatGludinRune` (F166) replaces Talking↔Gludin and Giran↔Talking:
    tickets 7905 and 7904, the ten-minute dwells, and the 15/10/5/1-minute
    shouts on both legs.
  - `BoatInnadrilTour` and `BoatRunePrimeval` already matched Salvation's
    waypoints, fares and timings. One port slip was fixed: Rune↔Primeval
    had its two "will leave for …" arrival lines (1989 and 1991) swapped
    between the harbors.
  - Ferries now join the visibility system. `World::boats` lists them, and
    `boats::visible_from` and `boats::description` serve the login sweep
    and the region-change sweep beside the airships. A ferry crossing
    regions at a waypoint goes through
    `visibility::vehicle_changed_region`, which the airships now share, so
    players it leaves behind get a `DeleteObject`. Because the port snaps a
    ferry from waypoint to waypoint, a ferry under way is described with
    its `VehicleDeparture` as well as its `VehicleInfo`.

**Content**
- **R16. Quests, done 2026-12-19.** Every quest script of Salvation's is
  ported. Some cannot be finished yet, for want of a boss or an instance: the
  list is under "The remaining 177 quests" in S12, and each comes with its
  boss (R18), instance (R17) or system.
- **R17. Instances:** done, 53 ported, the Ceremony of Chaos last (R21). Of Gracia's seeds, `GraciaSeedsManager`,
  `RequestSeedPhase` and `EnergySeeds` came with Tiat; the Seed of Annihilation and the
  Hellbound areas with R19. The loader reads
  `<territories>`, `respawnRandom` and a spawn line's `<parameters>` and
  `<minions>` since 2026-12-19.
- **R18. Bosses:** done 2026-12-19.
- **R19. Area AI:** done 2026-12-20. The last of it: the ceremony in Ancient
  Arcan City, the Limit Barrier and those who see through silent movement
  (`limit_barrier.rs`), how the guards of the castles stand
  (`siege_guards.rs`). F258. Krateis' Cube came with R21.
- **R23. The remaining `hasItemRequest` gates:** done 2026-12-20. The last
  were the warehouse bypasses, `CanSummonPet`, `OpChangeWeapon` and
  `canLogout`; no item has the condition `ConditionChangeWeapon`. The two
  prime-shop ones stay out with the shop.

- **R22. Olympiad match parity:** done 2026-12-20, the whole system and not
  the verdict alone. Eighty stadiums with one lasting instance each
  (`olympiad/stadium.rs`), the clock of `OlympiadGameTask`
  (`olympiad/matches.rs`), the verdict with its defaults, crashes, ties and
  the damage tally (`olympiad/verdict.rs`), the spectators, class bouts,
  registration in Java's order, the round's and the week's clock, the fight
  history on the heroes' pages (`olympiad_fights`), what is refused in the
  arena (`blockedInOlympiad`), and the Olympiad Manager, its buffer and the
  Monument of Heroes as this chronicle has them. F259. A stadium's instance
  is made when it is first needed, not at boot.

**Deferred under D7 (last)**
- **R20. Fortresses and fort siege:** done 2026-12-20. The siege, its
  barracks, flags and camps (`game_loop/fort`), who owns a fortress and what it
  earns and rents, the people in it (`fortress_services.rs`), its dungeon
  (`fortress_dungeon.rs`) and Pailaka, `//fortsiege`, the fortress' place at
  death, on the map, in the scrolls of escape and in the pledge windows. F260.
  The twenty fortresses and their garrisons are seeded by
  `m20261220_000001_fort_seed`. A click on a static object selects it, and a
  town map or an arena sign opens. `fortress.txt` plays a whole siege with the
  fake client. Whoever falls in a siege that is on, as a registered clan's
  member or a mercenary, takes Battleground Death Syndrome (5660), one level
  more each time up to 5 (`SiegeZone.onDieInside`, done 2026-12-21).
- **R21. Optional systems:** done 2026-12-20.
  - Alchemy (`items/alchemy.rs`), the Monster Book
    (`character/monster_book.rs`), F261; the seasonal events with the frame
    they stand on (`events/long_time_event.rs`), their shrines, event drops,
    `scripts/events/seasonal_events.rs` and `scripts/events/saving_santa.rs`, F262. The
    dates of every shipped event are past, so none runs until its
    `config.xml` is given new ones. Heavy Medal's drop period ends before it
    begins, so its medals never fall.
  - Krateis' Cube (`events/krateis_cube.rs`), F263; the Underground Coliseum
    (`events/underground_coliseum.rs`) with its best teams in the database,
    F264; the Ceremony of Chaos (`events/ceremony_of_chaos.rs`) with its
    nameless challengers, the month's Ruler, the daily mission and quests
    10748, 10749, 10813 and 10819, F265. Their times are UTC, as all of the
    port's are. PA points, which no arena pays, belong to the PC Café.
  - The gatekeepers of the Coliseum (`TeleportToUndergroundColiseum`) had been
    left out of R19.
- **R24. Left over**, found while SCOPE.md was rewritten: done 2026-12-20.
  - The lifts (`space/shuttles.rs`), F266.
  - The fences (`space/fences.rs`, `geo/fences.rs`) and the five commands of
    `AdminFence`, F267. A walker whom a door or a fence shuts out on the
    way stops in front of it (`position::stop_at_obstacles`, done
    2026-12-21), F268.
  - `PetSkillData.xml`: a servitor's orders took their level from the NPC
    template. 133 of those on the action bar were used at the wrong level, and
    26 not at all.
- **Still open: what Salvation's datapack leaves out** (2026-12-21). The
  port implements the Salvation chronicle, and these are holes in
  Salvation's own datapack, not port bugs. A fill from a later chronicle
  was tried and reverted: it would be another chronicle's data, not
  Salvation's. If there is time later, each needs its data written for
  Salvation, with the context below. "Later" = the nearest later Mobius
  chronicle (read at 368d1d560b0) that has the data.
  - **Skills Salvation ships without effects** (only shown, they do
    nothing):
    - Trasken's body strikes 14337–14339: physical damage in Fafurion.
    - The Balthus companions' spells 32131–32168 (Antharas' nest, 10555):
      Elena's heal 32150 (Salvation even has it as magic damage; Fafurion
      a HP/CP heal), recharge 32151, Ensemble Melody 32149, the yoke
      32167 (petrify + damage block) and its release 32168, all in
      Fafurion; Emblem of Salvation 32181 only in Orc Village. Without
      the yoke the hatchling nest keeps its own petrify stand-in
      (`hatchling_nests.rs`).
    - The Atelia Fortress spells, Poisonous Atelia 16526/16542, 23653,
      Kelbim's quakes 23693–23695/23700, Latana's 5714/5717/5719, Dark
      Breath 15238, Octavis' 14285, the Tainted Dimension's
      14265/14496/14497/14501: no later chronicle has effects either.
    - 171 more that our items, NPCs or code use (mostly buff and
      transformation scrolls) get effects in some later chronicle, 127 of
      them only in Orc Village; listed by re-running the census (effectless
      Salvation skill ids against Fafurion…Wolf Waker, same name).
  - **NPCs that cannot do what their script asks:** the Balthus Knight
    34372 is folk, so it ignores `BalthusKnights`' attack order (Fafurion
    makes it a friendly NPC); the tavern knights 34175 likewise (no later
    fix).
  - **Content with no instance, spawn or source:**
    - Camille's inner fort (instance 266): Erda's page has the "Script
      Camille enterInstance" button, but Salvation has neither
      `Camille.java` nor the template. Fafurion has both (enter through
      Erda, Mamut 26243 and Isburg 26244 open the way, the Transmission
      Unit 34324 takes the party up to Camille 26236). Needed for 10883.
    - No spawn anywhere: Seyo 32737, Darion 25603, Anais 25701/32796,
      Rieyi/Kyuori/Ende 33155/33406/33357/33358, Ekimus 29251 (10818),
      Merlot 34019 (10824), Kain 26235 (10883), Rafini 34356, Fairy
      Citizen 32923, the champions 25760–25770 (462), tavern 34202, the
      Atelia Safety Device 26130.
    - No source: 10824's certificates (45635, 45636, 46056, 46057,
      46058), the fish stew 47887 of 10876 (a Homunculus shop only),
      Fafurion's Reward 18485 drops nothing, the Emergency Whistle 46404.
    - 10529's Arima and Arimus 29326/29327 and items 48836/48837 are
      Fafurion's new Orfen content; the Heavy Medal event has an empty
      drop list everywhere.
- **From the review of PR #58:** done 2026-12-21.
  - `NotFriend`'s summon line: a summon's own target (the aim of its cast)
    is an enemy once every friendly leg has passed on it.
  - A time-limited item expires in the private warehouse too
    (`Item.endOfLife`'s `WAREHOUSE` arm), with the same message.
  - `UseItem`'s `!isAutoPlaying()` abort-attack flag needs no code: Java's
    `abortAttack()` acts only on a swing in flight, and `UseItem` never calls
    `useEquippableItem` during one (it waits for the swing or the cast to
    end), as the port does not.
  - `isDeleteAbnormalOnLeave` is read: such a buff is left out of the
    player's and the servitor's effect save. The servitor's save has Java's
    other refusals as well (`SummonStoreSkillCooltime`, an owner in an
    Olympiad match, not shared with a summon, heal herbs, plain toggles,
    dances, one row a skill).
  - `CaptchaManager` is ported (`moderation/captcha`, `Custom/Captcha.ini`,
    off on this dist). One picture is drawn when needed, not a thousand at
    boot; the letters are a built-in bitmap, there being no AWT font.
  - The launcher is removed; the Salvation client links come later.
  - The dashboard's data: `characters.online` and `onlinetime` are kept,
    every audit record Java writes is written (docs/LOGGING.md has the
    table), and the paperdoll's slot numbers are Salvation's.
- **Still open:**
  - The dashboard's icon atlas is the old client's: 220 of the datapack's
    5810 icon names (792 items) have no picture and show an empty socket
    until the atlas is rebuilt from a Salvation client.
- **The last code left:** done 2026-12-21.
  - The abnormal visuals are Salvation's whole enum (234), the shield
    stances (Focus Shield, Raise Shield, True Vanguard, Shield Wall) and 25
    more among them; `TALI_DECO_BAIUM`, which Salvation has not, is gone.
  - The pet window, transforms, NPC caps, walkers, item packs: see S7's
    carried-over notes, the Octavis section, F273 and F274.
  - Antharas' Heart lets a command channel in under its leader, all of it,
    as Java does; a party leader inside a channel is not a leader there.
  - The tests switched off for Salvation are on again: the skill coverage
    census (rebaselined: 1889 learnable ids, 12243 referenced, no unhandled
    name), the skill-tree gap test and the abnormal-visual test. No
    `TODO(…)` marker is left.
- **The last open notes:** done 2026-12-21.
  - Walking with the keyboard (`MoveToLocation`'s `_movementMode` 0,
    `KeyboardMovement`): no paths are taken, the wall ahead sends the walker
    back to the last place the server agreed on, and `ValidatePosition` keeps
    that place up to date short of shut doors. A click into solid ground is
    refused, an overloaded player is told why they cannot move, a z out of
    the world is put back, and a flying transformation flies (and is taken
    off past Gracia's edge). F269.
  - `Friend.checkAffectedObject` in full: besides party and clan, a
    command channel, an alliance, a siege side, and anybody neither flagged
    nor a PK, but nobody in a PvP zone, a duel or an Olympiad bout with the
    caster, nor of a clan at war with theirs.
  - A static object clicked from afar is walked to, then read.
  - The announcements table (`upkeep/announcements.rs`) with its auto
    announcements and the `//announces` pages (`admin/announcements.rs`);
    `//announce` and `//announce_crit` are announcement lines again, not
    system messages. F272.
  - Beleth's coffin over a restart, F270; the Sel Mahum cooks, F271.
- **Stay out** because the config disables them: Wedding, Captcha, the
  secondary password (`RequestEx2ndPassword*`), PC Café, Prime Shop
  (`RequestBR*`), Lucky Game, VIP attendance, the good/evil
  `FactionSystem.ini` (not the amity factions, which are ported),
  fake players, offline play and `custom/*`. `SellBuffs.ini` is enabled, and
  sell-buff is already ported. Wedding and Captcha would come back only if
  their ini is turned on.
- **The page buttons with no script behind them:** done 2026-12-22. Every
  `Script <Name>` a page calls was matched against the scripts by name;
  nineteen Java scripts were missing.
  - Ported: `ClassTransferTalk` (the village masters' first-transfer pages,
    Franco's sub-pages included, which Java's `onEvent` forgets), `Kamaloka`
    (the halls and labyrinths behind the six guard captains), and the area
    NPCs `Alexandria`, `Belas`, `Celestiel`, `Cerenas`, `Dinford`, `Fioren`,
    `Merlot`, `Statues` and `Zenya`.
  - Fixed while porting: Alexandria's agathion roll always gave the common
    one; Kamaloka's re-entry through the captain could not run, and its lock
    skipped a reset between 06:00 and 06:30.
  - Stay out, for the config disables them: `ClassMaster`
    (`ClassMaster.xml`, `classChangeEnabled="false"`), and under `custom/`
    `DelevelManager`, `Transmog`, `FactionSystem`, `Wedding`, `Rabbits`,
    `Race`, `CtF` and `Deathmatch`.
  - As in Java, fourteen masters carry the first-transfer button and no
    script lists them (Biotin, Yasheni, Newyear, Hector, Baryl, Drizzit,
    Shaka, Javier, Helminter, Maynard, Hagel, Ceci, Zoldart, Nizer).

**Housekeeping**
- `docs/SCOPE.md` was rewritten for Salvation on 2026-12-20.

### Cross-cutting, run in parallel
- Client tools and geodata are out of this plan (D5, D6).
- **Script hook signatures:** in Salvation, `onAttack`, `onKill` and `onSpawn` return void. Decide whether the Rust hook traits follow.

---

## Risks

| Risk | Mitigation |
|---|---|
| A Salvation commit auto-deploys to the live Interlude server | S0 first; no other milestone merges before it |
| No geodata for p140 | The user makes it from the client (D5); until then the server runs without |
| Re-baselined tests quietly encode Rust's own output | Every golden-number change cites the Java computation or a client capture |
| Paperdoll remap corrupts equipped items on a migrated DB | Dry-run on a prod DB copy; verify equipped-item counts before and after |
| Message-id regeneration renames ~1,248 constants | Do it as its own commit in S4, compile-error driven, with no behaviour changes mixed in |
| Content scope never ends | S12 is explicitly open-ended; ship a playable 1–40 slice first |
