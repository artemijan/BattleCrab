# Java coverage census (2026-12-23)

Every Java file of L2J_Mobius Salvation (`368d1d560b0`) is listed in one of
the seven files below, with its line count, its status and the port file
that carries it. **Status:**
- **audited**: a parity audit compared it;
- **partial**: only a slice was compared;
- **ported, not audited**;
- **not ported**;
- **n/a**: not needed, with the reason given.

Each file ends with its own suggested audit batches.

| Part | File | Units | Java lines | Audited (½ partial), units / lines | Strictly audited lines |
|---|---|---:|---:|---:|---:|
| Quests | [quests.md](quests.md) | 557 | 130,022 | 63 % / 67 % | 41 % |
| Core network packets | [core-network.md](core-network.md) | 908 | 140,189 | 38 % / 39 % | 33 % |
| Core managers and data | [core-managers-data.md](core-managers-data.md) | 144 | 40,091 | 38 % / 37 % | 18 % |
| Core AI, handler registries, timers, config, rest | [core-handler-ai-tasks.md](core-handler-ai-tasks.md) | 201 | 38,804 | 39 % / 32 % | 24 % |
| Core model | [core-model.md](core-model.md) | 424 | 134,393 | 24 % / 33 % | 12 % |
| AI, instance and event scripts | [scripts-ai-instances-events.md](scripts-ai-instances-events.md) | 449 | 100,329 | 14 % / 23 % | 22 % |
| Handler scripts (effects, conditions, targets, admin, items) | [scripts-handlers.md](scripts-handlers.md) | 747 | 75,975 | 12 % / 13 % | 10 % |
| **All** | | **3,430** | **659,803** | **31 % / 37 %** | **25 %** |

All counts leave n/a out. The parts used slightly different rules:
- **AI and instance scripts:** a port-time F-entry alone counts as "ported,
  not audited". With F-entries counted, that part is at 78 % of lines.
- **Core model:** `Player`, `Creature`, `Quest`, `Clan` and `Item` are
  "partial" because a few methods each were compared. That is why its strict
  figure (12 %) is far below its half-partial one.
- **Quests:** the figures include round 6.

## Not ported (36 units, 3,005 lines)

These need porting before they can be audited.
- **Packets:**
  - `ExPetInfo`: other players' view of a pet;
  - `PetInventoryUpdate`;
  - `PartySpelled`: party buff icons;
  - `ShortBuffStatusUpdate`;
  - `NpcInfoAbnormalVisualEffect`;
  - `ServerObjectInfo`;
  - `ShopPreviewList`;
  - the base `RequestNetPing`/`NetPing` (0xB1);
  - and a few more listed in core-network.md.
- **AI:** `DoorAI`. A struck door calls the siege defenders within their
  clan-help range.
- **Player and world tasks:**
  - `WarnUserTakeBreakTask`: the hourly "extended play" message;
  - `DismountTask` with `NoLandingZone`: no-landing zones never dismount a
    wyvern.
- **Scripts:** `Wastelands`, `GainakSiege`, `Zofan`, and the `Herphah`,
  `Tarti` and `Penny` page NPCs.
- **Handlers:**
  - the GM shift-click windows for Door, Item, Player, StaticObject and
    Summon;
  - the `InstanceZoneInfo` and `TeleportBookmark` player actions;
  - the `VoiceCommand` bypass.

## Order of the next audits

Reaching 90 % of lines means auditing roughly 350,000 more Java lines, about
70 batches of ~5,000 lines. One round of six agents covers six batches, so
this is about a dozen rounds. Each round below draws from several parts at
once, so its agents don't touch the same files. Batch numbers refer to each
file's own list.

1. **Round 7:**
   - net B0: an `NpcStringId` id test, like `wire_ids` (+42 k lines in one
     test);
   - port the "not ported" list above;
   - quests B1 and B2;
   - handlers B1 (damage, triggers, dispel effects);
   - core-ai B1 (`AttackableAI` and the monster AI).
2. **Round 8:**
   - model B1 (stats and formulas);
   - model B2 (`Creature`);
   - handlers B2 (crowd control);
   - handlers B3 (heals, buffs, over-time effects);
   - quests B3;
   - managers B1 (skill, NPC and item templates).
3. **Round 9:**
   - model B3 (HP, damage, the NPC side);
   - model B4 (skill runtime);
   - net B1 (session, enter world);
   - net B2 (info and status packets);
   - quests B4;
   - scripts B1 (town NPCs and services).
4. **Round 10:**
   - model B5–B8 (`Player`, in four slices);
   - net B3 (movement, attack, casting);
   - quests B5.
5. **Round 11:**
   - model B9 and B10 (items);
   - net B4 (inventory packets);
   - handlers B4 (item and click handlers);
   - managers B2 (spawns, zones, doors, instances);
   - quests B6.
6. **Round 12:**
   - handlers B5 (skill conditions);
   - handlers B6 (targets and affect scopes);
   - handlers B7 (typed stats);
   - core-ai B2 (player and summon AI, combat timers);
   - scripts B2;
   - quests B7.
7. **Rounds 13 onward:**
   - the remaining batches of each file in its own order: quests B8–B12,
     scripts B3–B16, net B5–B13, model B11–B21, managers B3–B6, core-ai
     B3–B5, handlers B8–B11;
   - then the admin batches A1–A4.

Items to leave for last, or skip, unless the setup changes:
- the geodata engine (core-ai B6): Salvation ships no geodata;
- the login server (core-ai B7–B8, net B14): only if production runs the
  Rust login server;
- anything marked off by config.
