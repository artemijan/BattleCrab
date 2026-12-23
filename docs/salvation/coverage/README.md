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
Rounds 7–9 are done (merged as `faf35f0bb`); the table above predates them.

**Priority from round 10 (2026-12-23):** core logic and the handler scripts
come first, quests come last. The core model, network packets, managers, core AI
and handler batches all go before any further quest batch.

4. **Round 10:**
   - model B5 and B6 (`Player`, parts 1 and 2, `PlayerStat`);
   - net B3 (movement, targeting, attack, casting);
   - handlers B4 (item and click handlers);
   - handlers B5 (skill conditions);
   - core-ai B2 (player and summon AI, combat timers).
5. **Round 11:**
   - model B7 and B8 (`Player`, parts 3 and 4);
   - net B4 (inventory packets);
   - handlers B6 (targets and affect scopes);
   - handlers B7 (typed stat effects);
   - managers B2 (spawns, zones, doors, instances).
6. **Round 12:**
   - model B9 and B10 (items);
   - handlers B8 (bypass, board, user commands, missions, punishments);
   - handlers B9 (summoning, gathering, aggro effects);
   - core-ai B3 (item conditions, item timers, daily missions);
   - core-ai B6 (geodata engine: real geodata now exists, `76bb0c99f`).
7. **Round 13:**
   - model B11 and B12 (the NPC world; cubics, traps, transforms);
   - handlers B10 (utility effects);
   - handlers B11 (plain stat effects and the registries);
   - managers B3 (skill trees, enchanting, item systems);
   - net B5 (the half-audited areas).
8. **Round 14:**
   - model B13 and B14 (summons and pets; zones and the world grid);
   - core-ai B4 (automation, handler dispatch, flood protection, HTML);
   - managers B4 (pets, clans, social, daily reset);
   - net B6 (NPC dialogs, html, messages);
   - net B7 (clan administration).
9. **Round 15:**
   - model B15 and B16 (`Quest` script API; quest runtime, instances, variables);
   - core-ai B5 (server lifecycle, login link, vehicles, schedules);
   - managers B5 (residences, vehicles, minigames, seasonal);
   - net B8 and B9 (clan board, pledge V2; party window and rooms).
10. **Round 16:**
    - model B17 and B18 (clans; castles and fortresses);
    - managers B6 (admin, moderation, services, infrastructure);
    - net B10 and B11 (skills and progression windows; command channel,
      duels and the rest).
11. **Round 17:**
    - model B19–B21 (player holders, economy leftovers, vehicles and misc);
    - net B12 and B13.
12. **Then:** scripts B2–B17 (AI, instances, events) and the admin batches
    A1–A4.
13. **Last:** quests B5–B12.

Items to leave for last, or skip, unless the setup changes:
- the login server (core-ai B7–B8, net B14): only if production runs the
  Rust login server;
- anything marked off by config.
