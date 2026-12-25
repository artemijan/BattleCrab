# Coverage census: core model (`gameserver/model/`)

Part: `java/org/l2jmobius/gameserver/model/` and every subpackage, in
L2J_Mobius `368d1d560b0`, `L2J_Mobius_05.0_Salvation`: 879 Java files, 161355 lines.
Census of 2026-12-23. One of seven parts; the other six cover the rest of the Java tree.

Method:
- Java files and line counts from `git ls-tree` / `git show … | wc -l` at the pinned commit.
- Audit status from `docs/salvation/parity-checked.md`, every
  `docs/salvation/parity-audit-*.md` (their findings, "Compared and found matching" and
  "Not reached" lists), and `docs/PLAN_SALVATION.md` (S5-S7 re-ports, F-list). A unit is
  **audited** when an audit compared it as a whole or nearly so, **partial** when an audit
  compared named methods of it (the note says which, and what is left).
- Port status from a grep of `crates/` for the Java class name (the port's doc comments name
  their Java source), checked by hand for every file the grep missed. **ported, not audited**
  means port code exists and no audit compared it; the location column names the main file(s).
- **n/a**: plain enums, getter-only data holders the port expresses as data, interfaces, Java
  infrastructure (event listeners, HTML paging, client-string builder), dead code with no Java
  caller, condition classes no item on this dist uses, and systems the dist's config turns off
  (prime shop, VIP attendance, fake players; SCOPE.md). Each row gives the reason.
- Port paths are under `crates/gameserver/src/` unless they start with `crates/`.
- Read only; no build was run.

## Summary

| Status | Units | Java lines |
|---|---:|---:|
| audited | 82 | 15809 |
| partial | 40 | 57478 |
| ported, not audited | 299 | 60921 |
| not ported | 3 | 185 |
| n/a | 455 | 26962 |
| **total** | **879** | **161355** |

Audited share, n/a excluded (424 units, 134393 lines), partial counted as half:

- by units: **24.1 %**
- by lines: **33.1 %**

The line figure is flattered by a few huge partial files: `Player` (15 366 lines),
`Quest` (6 384), `Creature` (6 119), `Item` (2 876), `Clan` (2 888) each had only a slice
compared, well under half. Counting partial as zero gives 19.3 % by units and **11.8 % by
lines**; that is the honest floor, and the batches below are sized against it.

Per package (units / lines):

| Package | audited | partial | ported, not audited | not ported | n/a |
|---|---|---|---|---|---|
| `(root)` |  |  | 3 / 2399 |  | 2 / 1264 |
| `actor` |  | 5 / 26632 | 3 / 932 |  |  |
| `actor/appearance` |  |  | 1 / 262 |  |  |
| `actor/enums/creature` |  |  | 1 / 103 |  | 8 / 456 |
| `actor/enums/npc` |  |  |  |  | 6 / 181 |
| `actor/enums/player` |  |  | 1 / 421 |  | 19 / 721 |
| `actor/holders/creature` |  |  | 3 / 1662 |  | 3 / 149 |
| `actor/holders/npc` |  |  | 3 / 968 |  | 11 / 1064 |
| `actor/holders/player` | 1 / 273 |  | 16 / 3875 |  | 6 / 458 |
| `actor/instance` | 5 / 650 | 8 / 2964 | 38 / 9456 |  | 1 / 39 |
| `actor/request` | 4 / 293 |  | 6 / 480 |  | 1 / 36 |
| `actor/stat` | 1 / 182 | 2 / 1037 | 5 / 1489 |  | 2 / 98 |
| `actor/status` |  | 1 / 442 | 10 / 1012 |  |  |
| `actor/tasks/attackable` |  |  | 1 / 54 |  | 1 / 49 |
| `actor/tasks/creature` |  |  | 1 / 45 |  |  |
| `actor/tasks/npc` |  |  | 1 / 75 |  |  |
| `actor/tasks/npc/trap` |  |  | 3 / 162 |  |  |
| `actor/tasks/npc/walker` |  |  | 1 / 45 |  |  |
| `actor/tasks/player` | 3 / 138 |  | 11 / 683 | 2 / 96 | 2 / 85 |
| `actor/templates` |  | 1 / 1401 | 3 / 990 |  | 1 / 248 |
| `actor/transform` |  |  | 2 / 847 |  | 4 / 177 |
| `alchemy` |  |  |  |  | 1 / 108 |
| `announce` |  |  | 3 / 472 |  | 2 / 107 |
| `beautyshop` |  |  |  |  | 2 / 122 |
| `buylist` |  |  | 1 / 186 |  | 1 / 78 |
| `captcha` |  |  | 1 / 208 |  | 1 / 34 |
| `clan` | 1 / 57 | 2 / 3235 | 2 / 1156 |  | 2 / 100 |
| `clan/entry` |  |  |  |  | 3 / 315 |
| `clan/enums` |  |  |  |  | 5 / 203 |
| `clientstrings` |  |  |  |  | 4 / 294 |
| `commission` | 3 / 382 |  |  |  |  |
| `conditions` |  |  | 34 / 2224 |  | 70 / 4146 |
| `cubic` |  |  | 2 / 637 |  | 2 / 59 |
| `cubic/conditions` |  |  | 3 / 164 |  | 1 / 29 |
| `effects` |  |  | 4 / 378 |  | 1 / 45 |
| `ensoul` |  |  |  |  | 3 / 189 |
| `events` |  |  |  |  | 5 / 966 |
| `events/* (subpackages)` |  |  |  |  | 140 / 7760 |
| `fishing` | 6 / 798 |  |  |  |  |
| `groups` | 2 / 1339 | 1 / 228 | 1 / 262 |  | 2 / 65 |
| `groups/matching` |  |  | 3 / 491 |  | 4 / 130 |
| `html` |  |  |  |  | 6 / 290 |
| `html/formatters` |  |  |  |  | 2 / 66 |
| `html/pagehandlers` |  |  |  |  | 2 / 128 |
| `html/styles` |  |  |  |  | 2 / 109 |
| `instancezone` |  | 2 / 2192 |  |  | 3 / 83 |
| `instancezone/conditions` | 14 / 870 |  |  |  |  |
| `interfaces` |  |  |  |  | 5 / 249 |
| `item` | 1 / 185 | 1 / 1078 | 3 / 601 |  | 1 / 306 |
| `item/appearance` |  |  | 1 / 566 |  | 5 / 194 |
| `item/auction` | 7 / 1545 |  |  |  |  |
| `item/combination` |  |  |  |  | 3 / 129 |
| `item/enchant` |  | 3 / 508 | 3 / 282 |  | 1 / 27 |
| `item/enchant/attribute` |  |  |  |  | 1 / 60 |
| `item/enums` |  |  | 2 / 321 |  | 7 / 332 |
| `item/holders` |  |  | 2 / 588 |  | 14 / 920 |
| `item/instance` |  | 1 / 2876 |  |  |  |
| `item/type` |  |  | 3 / 318 |  | 4 / 187 |
| `itemcontainer` | 4 / 410 | 1 / 125 | 4 / 4451 |  | 2 / 67 |
| `krateisCube` |  |  | 2 / 956 |  | 2 / 84 |
| `olympiad` | 15 / 5631 |  |  |  |  |
| `options` | 4 / 228 |  | 2 / 368 |  | 4 / 163 |
| `petition` |  |  | 1 / 176 |  | 2 / 68 |
| `primeshop` |  |  |  |  | 2 / 248 |
| `punishment` |  |  | 1 / 265 |  | 2 / 82 |
| `residences` | 2 / 257 | 3 / 973 |  |  | 4 / 218 |
| `script` |  | 2 / 7256 | 5 / 1335 |  | 6 / 305 |
| `script/timers` |  |  | 2 / 481 |  | 2 / 62 |
| `shuttle` |  |  | 2 / 209 |  | 1 / 82 |
| `siege` | 2 / 1934 | 3 / 3944 | 3 / 271 |  | 12 / 493 |
| `siege/manor` | 4 / 287 |  |  |  |  |
| `skill` |  |  | 10 / 5396 |  | 7 / 375 |
| `skill/enums` |  |  |  |  | 15 / 506 |
| `skill/holders` |  |  | 1 / 282 |  | 4 / 269 |
| `skill/targets` |  |  |  |  | 3 / 171 |
| `spawns` |  |  | 4 / 1742 |  |  |
| `stats` |  | 1 / 1671 | 5 / 1112 |  | 1 / 28 |
| `stats/finalizers` |  |  | 29 / 2259 |  |  |
| `stats/functions` |  |  | 4 / 335 |  | 4 / 187 |
| `teleporter` |  | 1 / 381 |  |  | 1 / 104 |
| `undergroundColiseum` |  |  | 5 / 1274 |  | 2 / 110 |
| `variables` |  |  | 5 / 1313 |  | 1 / 74 |
| `zone` |  |  | 4 / 1048 |  | 2 / 87 |
| `zone/form` |  |  | 3 / 511 |  |  |
| `zone/type` | 3 / 350 | 2 / 535 | 26 / 2323 | 1 / 89 | 4 / 324 |

## Full table

Rows of four or more files in one package with the same status, location and note are
folded into one row that names every file. Paths are relative to `model/`.

### `(root)`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `Location.java` | 232 | n/a | model.rs | value type (x, y, z, heading) |
| `StatSet.java` | 1032 | n/a |  | Java's generic property map; the port parses into typed structs |
| `World.java` | 901 | audited | world.rs | parity-audit-2026-12-24-round14-zones-world §8 |
| `WorldObject.java` | 1062 | audited | model/components/space.rs | parity-audit-2026-12-24-round14-zones-world §8 |
| `WorldRegion.java` | 436 | audited | world.rs, game_loop/npc/ai.rs | parity-audit-2026-12-24-round14-zones-world §8. Left: 3D regions, explicit IDLE→ACTIVE wake |

### `actor`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `actor/Attackable.java` | 1892 | partial | model/npc.rs, game_loop/combat/death/rewards.rs, game_loop/combat/death/rewards/drops.rs, game_loop/combat/damage/npc_receive.rs, game_loop/npc/ai/hate.rs | audited, round 9 (parity-audit-2026-12-23-round9-hp-npc §5: hate list, getHating, over-hit, CC loot claim, raid curse, sweep flag); parity-audit-2026-12-22 §A Drops, Exp and SP; parity-audit-2026-12-23-round3 heroes 2.2 (raid points); parity-audit-2026-12-23-round4-manor (setSeeded). Not reached: returnHome; champion instance gate left (ChampionEnable off) |
| `actor/Creature.java` | 6119 | partial | game_loop/combat/, game_loop/skills/, game_loop/space/ | audited, round 8 (parity-audit-2026-12-23-round8-creature); also removeSkill (round 3 heroes 2.5) and the shot recharge (parity-audit-2026-12-22 Shots). Not reached: broadcastMoveToLocation, NPC broadcastStatusUpdate, DOUBLE_CAST, AI wiring, stat accessors. Left: mid-walk speed change, player walk z, NPC no-path fallbacks, the cast break's place in doAttack, swing timing by weapon type |
| `actor/Npc.java` | 2052 | partial | model/npc.rs, game_loop/npc.rs, game_loop/npc/death.rs, game_loop/combat/target/npc_chat.rs, game_loop/combat/target/attackable.rs | audited, round 9 (parity-audit-2026-12-23-round9-hp-npc §6: showChatWindow, doDie and the MP reward, canInteract); rechargeShots (second pass). Not reached: getCastle/getClanHall, sendInfo. Left: showChatWindow's ActionFailed outside the click path, the NPC_GENERAL say radius |
| `actor/Playable.java` | 338 | partial | game_loop/combat/pvp.rs | audited, round 9 (parity-audit-2026-12-23-round9-hp-npc §6: doDie; isPlayable in the damage path §1.1). Not reached: checkIfPvP and the rest past doDie |
| `actor/Player.java` | 15366 | partial | model.rs, game_loop/character/, game_loop/combat/death/, game_loop/items/equip.rs, game_loop/combat/pvp.rs | lines 1-8000 audited, round 10; lines 8000-end audited, round 11. Lines 1-4000 (parity-audit-2026-12-23-round10-player-a): getRelation, PvP flag, setReputation, recommendations, fame/raid points/clan contribution, refreshOverloaded, refreshExpertisePenalty, useEquippableItem, isSiegeFriend, processScriptEvent, quest-state storage, adena and the addItem/destroyItem family. Lines 4000-8000 (parity-audit-2026-12-23-round10-player-b): pickup, setTarget, CharInfo/reputation relation cache, trade callbacks, mount, restore/store; left: party-window hysteresis, Olympiad fighter lastLoc, restore Z through geodata, disarm combat-flag/abortAttack. Earlier slices: sitDown/standUp, death and karma/PK/PvP, reviveRequest, setPlayerClass, setActiveClass/subclass add, rewardSkills/removeSkill, setHero, private-store paths, enchant gates (parity-audit-2026-12-22 §A–F, parity-audit-2026-12-22-round2 §1, parity-audit-2026-12-23-round3 heroes, parity-audit-2026-12-23-round4-fishing §7). Lines 12000-end and deleteMe (parity-audit-2026-12-23-round11-player-d): deleteMe (snoop unlink, ExPledgeCount), getSkillList (alchemy, transform filter), sendInfo store title and transform CharInfo, startFameTask gates, fall damage vs teleport protection, souls/charges, Shilen's Breath, bookmarks, faction, monster book; left: mount feeding, silence-mode exclusion, Olympiad damage tally. Lines 8000-12000 (parity-audit-2026-12-23-round11-player-c): isAutoAttackable, useMagic's gates and reuse line, canDuel, observer mode, setMount's strider skill, onTeleported's movie, setHiding/onPlayerEnter GM lines, sendSkillList's flags; left: restoreEffects, the HTML action cache, getAttachedSkill/double cast. Not compared: in 1-4000, findFistsWeaponItem, regiveTemporarySkills, giveAvailableSkills, the recipe book, transferItem, getRace's PLAYER_RACE variable |
| `actor/Summon.java` | 1203 | audited | game_loop/servitor.rs, game_loop/combat/damage_message.rs, game_loop/space/visibility.rs | parity-audit-2026-12-22-round2 pets §1–2, §5; parity-audit-2026-12-24-round14-summons-pets §1–2 (summon type byte, sendInfo to the owner, onTeleported's status, isInvul, isAutoAttackable, damage messages, doDie). Left: setImmobilized's follow memory, SummonInfo's water/fly/transform blocks |
| `actor/Tower.java` | 78 | audited, round 16 | game_loop/siege/battlefield.rs | parity-audit-2026-12-24-round16-castles-forts §3.1–3.2 (isAutoAttackable, onAction) |
| `actor/Vehicle.java` | 516 | audited, round 17 | game_loop/space/boats.rs, game_loop/space/airships.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §2 |

### `actor/appearance`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `actor/appearance/PlayerAppearance.java` | 262 | audited, round 17 | model.rs | parity-audit-2026-12-24-round17-player-holders §8.1 |

### `actor/enums/creature`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `actor/enums/creature/AttackType.java` | 40 | n/a | network/server_packets/combat.rs | plain enum |
| `actor/enums/creature/AttributeType.java` | 103 | audited, round 17 | model/stats.rs | parity-audit-2026-12-24-round17-player-holders §8.3 |
| `actor/enums/creature/DoorOpenType.java` | 30 | n/a | data/door_data.rs | plain enum |
| `actor/enums/creature/FenceState.java` | 45 | n/a | data/fence_data.rs | plain enum |
| `actor/enums/creature/InstanceType.java` | 165 | n/a |  | Java class-hierarchy tag; the port uses components |
| `actor/enums/creature/Position.java` | 58 | n/a | model/formulas/physical.rs | plain enum |
| `actor/enums/creature/Race.java` | 51 | n/a | enums.rs | plain enum |
| `actor/enums/creature/Team.java` | 39 | n/a | model/event.rs | plain enum |
| `actor/enums/creature/TrapAction.java` | 28 | n/a |  | plain enum |

### `actor/enums/npc`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `actor/enums/npc/AISkillScope.java` | 37 | n/a | data/npc_ai_skills.rs | plain enum |
| `actor/enums/npc/AIType.java` | 30 | n/a | game_loop/npc/ai.rs | plain enum |
| `actor/enums/npc/DropType.java` | 31 | n/a | game_loop/combat/death/rewards/drops.rs | plain enum |
| `actor/enums/npc/MpRewardAffectType.java` | 26 | n/a |  | plain enum |
| `actor/enums/npc/MpRewardType.java` | 26 | n/a |  | plain enum |
| `actor/enums/npc/RaidBossStatus.java` | 31 | n/a |  | plain enum |

### `actor/enums/player`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `actor/enums/player/AdminTeleportType.java` | 33 | n/a | game_loop/space/position.rs | plain enum |
| `actor/enums/player/ChatBroadcastType.java` | 32 | n/a |  | plain enum |
| `actor/enums/player/DailyMissionStatus.java` | 52 | n/a | model/components/player.rs | plain enum |
| `actor/enums/player/DuelResult.java` | 32 | n/a | game_loop/combat/duel.rs | plain enum |
| `actor/enums/player/GroupType.java` | 55 | n/a | game_loop/space/instances.rs | plain enum |
| `actor/enums/player/IllegalActionPunishmentType.java` | 43 | n/a | model/punishment.rs | plain enum |
| `actor/enums/player/MacroType.java` | 32 | n/a | model/shortcut.rs | plain enum |
| `actor/enums/player/MacroUpdateType.java` | 44 | n/a | network/server_packets/shortcut.rs | plain enum |
| `actor/enums/player/MountType.java` | 49 | n/a | model.rs | plain enum |
| `actor/enums/player/PlayerAction.java` | 46 | n/a | config/flood_protector.rs | plain enum |
| `actor/enums/player/PlayerClass.java` | 421 | audited, round 17 | model/class_names.rs | parity-audit-2026-12-24-round17-player-holders §8.2 (all 155 entries) |
| `actor/enums/player/PlayerState.java` | 34 | n/a |  | plain enum |
| `actor/enums/player/PrivateStoreType.java` | 57 | n/a | game_loop/commerce/private_store.rs | plain enum |
| `actor/enums/player/Sex.java` | 28 | n/a | data/item_cond.rs | plain enum |
| `actor/enums/player/ShortcutType.java` | 32 | n/a | network/server_packets/shortcut.rs | plain enum |
| `actor/enums/player/SocialClass.java` | 39 | n/a | data/pledge_skill_tree.rs | plain enum |
| `actor/enums/player/SubclassInfoType.java` | 27 | n/a | network/enter_world.rs | plain enum |
| `actor/enums/player/SubclassType.java` | 27 | n/a | network/enter_world.rs | plain enum |
| `actor/enums/player/TeleportType.java` | 29 | n/a | data/teleporter_data.rs | plain enum |
| `actor/enums/player/TeleportWhereType.java` | 30 | n/a | game_loop/combat/death/restart.rs | plain enum |

### `actor/holders/creature`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `actor/holders/creature/DoorRequestHolder.java` | 37 | n/a |  | one-field holder for the door-open dialog |
| `actor/holders/creature/EffectList.java` | 1357 | partial | game_loop/skills/abnormal.rs, game_loop/skills/effects/continuous.rs, model/player_buffs.rs | audited, round 9 (parity-audit-2026-12-23-round9-skill-runtime §3). Not reached: the GM `canGiveDamage` debuff gate, the `is7Signs` eviction exemption |
| `actor/holders/creature/Hit.java` | 113 | audited, round 17 | network/server_packets/combat.rs | parity-audit-2026-12-24-round17-player-holders §7.3 |
| `actor/holders/creature/IgnoreSkillHolder.java` | 54 | n/a |  | counter holder for Creature's ignored skill effects |
| `actor/holders/creature/TimeStamp.java` | 192 | partial | model.rs | audited, round 9 (parity-audit-2026-12-23-round9-skill-runtime): skill half read only. Not reached: the item-reuse half, `getRemaining` rounding |
| `actor/holders/creature/VehiclePathPoint.java` | 58 | n/a | model/boat.rs | data holder |

### `actor/holders/npc`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `actor/holders/npc/AggroInfo.java` | 246 | audited, round 13 | model/npc.rs | parity-audit-2026-12-23-round13-npc-world §7 |
| `actor/holders/npc/BuffSkillHolder.java` | 67 | n/a |  | data holder |
| `actor/holders/npc/ChanceLocation.java` | 38 | n/a | data/spawn_data.rs | data holder |
| `actor/holders/npc/DamageDoneInfo.java` | 60 | n/a |  | data holder |
| `actor/holders/npc/DropGroupHolder.java` | 61 | n/a | data/npc_data.rs | data holder |
| `actor/holders/npc/DropHolder.java` | 69 | n/a | data/npc_data.rs | data holder |
| `actor/holders/npc/EventDropHolder.java` | 56 | n/a | game_loop/events/long_time_event.rs | data holder |
| `actor/holders/npc/FakePlayerHolder.java` | 270 | n/a | data/fake_player_data.rs | fake players: FakePlayers.ini disabled (SCOPE.md); ported behind `EnableFakePlayers`, round 42 (`parity-audit-2026-12-24-round42-backlog-fake.md`) |
| `actor/holders/npc/MinionHolder.java` | 98 | n/a | data/npc_data.rs | data holder |
| `actor/holders/npc/MinionList.java` | 427 | audited, round 13 | game_loop/npc/minions.rs | parity-audit-2026-12-23-round13-npc-world §3 |
| `actor/holders/npc/TeleporterQuestRecommendationHolder.java` | 60 | n/a |  | data holder |
| `actor/holders/npc/WalkInfo.java` | 295 | audited, round 13 | game_loop/npc/walkers.rs | parity-audit-2026-12-23-round13-npc-world §7 |
| `actor/holders/npc/WalkNode.java` | 153 | n/a | data/route_data.rs | data holder |
| `actor/holders/npc/WalkRoute.java` | 132 | n/a | data/route_data.rs | data holder |

### `actor/holders/player`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `actor/holders/player/ArenaParticipantsHolder.java` | 179 | audited, round 17 | model/event.rs | parity-audit-2026-12-24-round17-player-holders §7.2 |
| `actor/holders/player/AttendanceInfoHolder.java` | 46 | n/a |  | VIP attendance: config-disabled (SCOPE.md) |
| `actor/holders/player/AutoPlaySettingsHolder.java` | 101 | n/a | game_loop/automation/ | settings holder |
| `actor/holders/player/AutoUseSettingsHolder.java` | 114 | n/a | game_loop/automation/ | settings holder |
| `actor/holders/player/BlockList.java` | 273 | audited | game_loop/social/chat/block_list.rs | parity-audit-2026-12-22-round2 §2 Friends and block list |
| `actor/holders/player/ClassInfoHolder.java` | 74 | n/a | data/class_list_data.rs | data holder |
| `actor/holders/player/ContactList.java` | 185 | audited, round 17 | game_loop/social/contacts.rs | parity-audit-2026-12-24-round17-player-holders §3.1 |
| `actor/holders/player/Couple.java` | 164 | audited, round 17 | game_loop/social/couple_action.rs | parity-audit-2026-12-24-round17-player-holders §3.2. Left: wedding mod (AllowWedding = False) not ported; couple_action.rs is the unrelated social action |
| `actor/holders/player/CursedWeapon.java` | 689 | audited, round 17 | game_loop/items/cursed_weapon.rs, game_loop/admin/cursed_weapons.rs | parity-audit-2026-12-24-round17-player-holders §2 (drop via doItemDrop with scatter and protection, pickup gates, mounted picker, death-drop scatter). Left: increaseKills broadcasts UserInfo |
| `actor/holders/player/DailyMissionDataHolder.java` | 170 | audited, round 17 | game_loop/clans/mission.rs | parity-audit-2026-12-24-round17-player-holders §7.1 |
| `actor/holders/player/DailyMissionPlayerEntry.java` | 102 | audited, round 17 | model.rs | parity-audit-2026-12-24-round17-player-holders §7.1 |
| `actor/holders/player/Duel.java` | 1100 | audited, round 17 | game_loop/combat/duel.rs, game_loop/party/membership.rs | parity-audit-2026-12-24-round17-player-holders §1 (countdown, start, condition check, kneel and end, surrender, party leave; J fixed: last-man-standing, stranded arena). Left: arena closed after the teleport home, fixed arena spawns |
| `actor/holders/player/Macro.java` | 115 | audited, round 17 | model/shortcut.rs | parity-audit-2026-12-24-round17-player-holders §4 |
| `actor/holders/player/MacroCmd.java` | 86 | audited, round 17 | model/shortcut.rs | parity-audit-2026-12-24-round17-player-holders §4 |
| `actor/holders/player/MacroList.java` | 232 | audited, round 17 | model/shortcut.rs | parity-audit-2026-12-24-round17-player-holders §4.1 (255-character cut); SHORTCUT-command macros accepted as Java (round28-backlog-misc §1) |
| `actor/holders/player/Mentee.java` | 132 | audited, round 17 | game_loop/social/mentoring.rs | parity-audit-2026-12-24-round17-player-holders §3.3 |
| `actor/holders/player/MovieHolder.java` | 71 | audited, round 17 | game_loop/admin/effects.rs | parity-audit-2026-12-24-round17-player-holders §6.2 |
| `actor/holders/player/Radar.java` | 133 | audited, round 17 | game_loop/quests/ctx_player.rs, scheduler.rs | parity-audit-2026-12-24-round17-player-holders §6.1 (marker set never read in this tree) |
| `actor/holders/player/Shortcut.java` | 135 | audited, round 17 | model/shortcut.rs | parity-audit-2026-12-24-round17-player-holders §4 |
| `actor/holders/player/Shortcuts.java` | 238 | audited, round 17 | game_loop/client/shortcuts.rs | parity-audit-2026-12-24-round17-player-holders §4.2 (one ShortcutInit per removed slot). Left: updateShortcuts keeps characterType |
| `actor/holders/player/SubClassHolder.java` | 144 | audited, round 17 | model.rs | parity-audit-2026-12-24-round17-player-holders §5. Left: no restore clamp of a stored level/exp |
| `actor/holders/player/SummonRequestHolder.java` | 49 | n/a |  | data holder |
| `actor/holders/player/TeleportBookmark.java` | 74 | n/a | model.rs | data holder |

### `actor/instance`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `actor/instance/AirShip.java` | 189 | audited, round 17 | game_loop/space/airships.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §2 |
| `actor/instance/Artefact.java` | 94 | audited, round 16 | game_loop/combat/target/attackable.rs | parity-audit-2026-12-24-round16-castles-forts §3.3 |
| `actor/instance/Block.java` | 168 | audited, round 17 | game_loop/events/block_checker.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §6 |
| `actor/instance/Boat.java` | 99 | audited, round 17 | game_loop/space/boats.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §2 |
| `actor/instance/BroadcastingTower.java` | 66 | audited, round 17 | game_loop/space/observation.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §6 |
| `actor/instance/Chest.java` | 103 | audited, round 13 | game_loop/npc.rs | parity-audit-2026-12-23-round13-npc-world §2 |
| `actor/instance/CommissionManager.java` | 60 | audited, round 17 | game_loop/commerce/commission.rs | parity-audit-2026-12-24-round17-economy-leftovers §5 (isAutoAttackable already in); round4-auction §1 |
| `actor/instance/ControlTower.java` | 100 | audited | game_loop/siege/battlefield.rs | parity-audit-2026-12-23-round3 §4.2 and Compared (tower count, doDie) |
| `actor/instance/ControllableAirShip.java` | 349 | audited, round 17 | game_loop/space/clan_airships.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §2. Left: helm click unreachable (no controllable airship spawns) |
| `actor/instance/Decoy.java` | 288 | audited | game_loop/npc/decoy.rs, game_loop/skills/effects/summoning.rs | parity-audit-2026-12-23-round13-skill-objects §3 (was spawned as a plain NPC; now the decoy with its skill/hate tasks, life, CharInfo, isAutoAttackable) |
| `actor/instance/Defender.java` | 243 | audited, round 16 | game_loop/siege/ (guards) | parity-audit-2026-12-24-round16-castles-forts §4 (addDamage, isAutoAttackable, hasRandomAnimation). Left: returnHome, useMagic, addDamageHate skip, onAction height (siege guard AI) |
| `actor/instance/Door.java` | 727 | audited, round 17 | game_loop/npc/doors.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §1. Left: `Die` packet on a broken gate, group/child cascades (none on the dist) |
| `actor/instance/Doorman.java` | 172 | audited, round 16 | game_loop/fort/console.rs | parity-audit-2026-12-24-round16-castles-forts §7. Left: isAutoAttackable for a monster (never asked) |
| `actor/instance/Doppelganger.java` | 260 | audited | game_loop/npc/doppelganger.rs | parity-audit-2026-12-23-round13-skill-objects §3. Left: pvp flag and team copied at spawn, the 3-arg reduceCurrentHp message |
| `actor/instance/EffectPoint.java` | 158 | audited | game_loop/skills/effect_point.rs | parity-audit-2026-12-23-round13-skill-objects §2 (onAction/onActionShift ActionFailed) |
| `actor/instance/EventMonster.java` | 62 | audited, round 13 | game_loop/npc/spawn.rs | parity-audit-2026-12-23-round13-npc-world §6 |
| `actor/instance/FeedableBeast.java` | 39 | n/a |  | empty marker class |
| `actor/instance/Fence.java` | 176 | audited, round 17 | game_loop/space/fences.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §6 |
| `actor/instance/Fisherman.java` | 94 | audited | game_loop/skills/acquire.rs | parity-audit-2026-12-22-round2 skill learning Compared (showFishSkillList); parity-audit-2026-12-23-round4-fishing |
| `actor/instance/FlameTower.java` | 83 | audited | game_loop/siege/battlefield.rs | parity-audit-2026-12-23-round3 §4.5 |
| `actor/instance/FlyTerrainObject.java` | 56 | audited, round 13 | game_loop/npc/spawn.rs | parity-audit-2026-12-23-round13-npc-world §6 |
| `actor/instance/Folk.java` | 122 | audited | game_loop/skills/acquire.rs | parity-audit-2026-12-22-round2 §1.4 and Compared (showSkillList) |
| `actor/instance/FortCommander.java` | 189 | audited, round 16 | game_loop/fort/npcs.rs | parity-audit-2026-12-24-round16-castles-forts §4–5 (shouts, killedCommander, isAutoAttackable). Left: returnHome (AI) |
| `actor/instance/FortDoorman.java` | 97 | audited, round 16 | game_loop/fort/console.rs | parity-audit-2026-12-24-round16-castles-forts §7 |
| `actor/instance/FortLogistics.java` | 242 | audited, round 16 | game_loop/fort/console.rs | parity-audit-2026-12-24-round16-castles-forts §7, §4.3 |
| `actor/instance/FortManager.java` | 1059 | ported, not audited | game_loop/fort/console.rs |  |
| `actor/instance/FriendlyMob.java` | 56 | audited, round 13 | game_loop/npc/spawn.rs | parity-audit-2026-12-23-round13-npc-world §6; left: no AI |
| `actor/instance/FriendlyNpc.java` | 176 | audited, round 13 | game_loop/npc/spawn.rs | parity-audit-2026-12-23-round13-npc-world §6 |
| `actor/instance/GrandBoss.java` | 75 | audited, round 13 | game_loop/combat/death/progression.rs | parity-audit-2026-12-23-round13-npc-world §2 |
| `actor/instance/Guard.java` | 235 | audited, round 13 | game_loop/npc/ai/perception.rs, game_loop/npc/spawn.rs | parity-audit-2026-12-23-round13-npc-world §1 |
| `actor/instance/KrateisCubeManager.java` | 149 | audited, round 17 | game_loop/events/krateis_cube.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §3 |
| `actor/instance/KrateisMatchManager.java` | 113 | audited, round 17 | game_loop/npc/spawn.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §3 |
| `actor/instance/Merchant.java` | 99 | audited, round 17 | game_loop/commerce/shop.rs | parity-audit-2026-12-24-round17-economy-leftovers §5 (isAutoAttackable F, showBuyWindow compared) |
| `actor/instance/Monster.java` | 227 | audited, round 13 | game_loop/npc.rs | parity-audit-2026-12-23-round13-npc-world §2 |
| `actor/instance/Pet.java` | 1497 | audited | game_loop/servitor/pet.rs, game_loop/combat/death/resurrect.rs | parity-audit-2026-12-22-round2 pets §3; parity-audit-2026-12-24-round14-summons-pets §3 (doRevive's Revive packet, destroyControlItem, item handling, getSkillLevel). Left: doRevive's setRunning, dropAllItems (no caller) |
| `actor/instance/PetManager.java` | 484 | audited | game_loop/servitor/evolve.rs | parity-audit-2026-12-24-round14-summons-pets §4. Left: EvolveFinalizer's MagicSkillLaunched, 36478's restore-unsummonpet window (npc not spawned) |
| `actor/instance/RaceManager.java` | 381 | audited, round 17 | game_loop/activities/monster_race.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §5. Left: mdt_history lane vs index (round 15 §8.6) |
| `actor/instance/RaidBoss.java` | 85 | audited, round 13 | game_loop/combat/death/progression.rs | parity-audit-2026-12-23-round13-npc-world §2. Earlier: parity-audit-2026-12-22 status (getVitalityPoints, raid exp) |
| `actor/instance/SchemeBuffer.java` | 884 | audited, round 17 | data/scheme_buffer.rs | parity-audit-2026-12-24-round17-economy-leftovers §10. Left: NPC 50008 not spawned on the dist, its pages not ported |
| `actor/instance/Servitor.java` | 619 | audited | game_loop/servitor/restore.rs, game_loop/servitor/lifetime.rs | parity-audit-2026-12-22-round2 pets §4; parity-audit-2026-12-24-round14-summons-pets §5 |
| `actor/instance/Shuttle.java` | 152 | audited, round 17 | game_loop/space/shuttles.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §2 |
| `actor/instance/SiegeFlag.java` | 196 | audited, round 16 | game_loop/siege/battlefield.rs | parity-audit-2026-12-23-round3 §5.2; parity-audit-2026-12-24-round16-castles-forts §8. Left: onAction's 100 height limit |
| `actor/instance/StaticObject.java` | 208 | audited, round 17 | model/static_object.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §6 |
| `actor/instance/TamedBeast.java` | 604 | audited | game_loop/servitor/tamed_beast.rs, game_loop/combat/target.rs | parity-audit-2026-12-24-round14-summons-pets §6 (only the Freya form exists on Salvation). Left: the non-Freya buff/heal/duration branches (nothing spawns them) |
| `actor/instance/Teleporter.java` | 251 | audited | game_loop/npc/teleporter.rs | parity-audit-2026-12-22 §C Gatekeepers + parity-checked (routing, fees, noble gate, quest recommendations) |
| `actor/instance/TerrainObject.java` | 55 | audited, round 13 | game_loop/npc/spawn.rs | parity-audit-2026-12-23-round13-npc-world §6 |
| `actor/instance/Trap.java` | 389 | audited | game_loop/skills/trap.rs | parity-audit-2026-12-23-round13-skill-objects §2. Left: Olympiad visibility by side |
| `actor/instance/UCHelper.java` | 94 | audited, round 17 | game_loop/events/underground_coliseum.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §4 |
| `actor/instance/UCManager.java` | 286 | audited, round 17 | game_loop/events/underground_coliseum.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §4 |
| `actor/instance/UCTower.java` | 91 | audited, round 17 | game_loop/events/underground_coliseum.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §4 |
| `actor/instance/VillageMaster.java` | 340 | audited, round 16 | game_loop/client/bypass.rs, game_loop/clans/ | parity-audit-2026-12-24-round16-clans §6 (change_clan_leader, instant activation, create/dissolve ally, dissolve/recover clan; Salvation has no sub-pledge or rename bypasses). Earlier: parity-audit-2026-12-22 §C Clan (create, join, level-up) and §D class pages. Left: alliance names accept non-decimal numerics |
| `actor/instance/Warehouse.java` | 68 | audited, round 17 | game_loop/commerce/warehouse.rs | parity-audit-2026-12-24-round17-economy-leftovers §5 (isAutoAttackable F) |

### `actor/request`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `actor/request/AbilityLearnRequest.java` | 40 | audited, round 17 | game_loop/skills/ability.rs | parity-audit-2026-12-24-round17-economy-leftovers §9.2 |
| `actor/request/AbstractRequest.java` | 91 | audited, round 17 | model/components/commerce.rs | parity-audit-2026-12-24-round17-economy-leftovers §9.2 |
| `actor/request/AdenaDistributionRequest.java` | 79 | audited, round 17 | model/components/social.rs | parity-audit-2026-12-24-round17-economy-leftovers §9.2 |
| `actor/request/CompoundRequest.java` | 72 | audited | game_loop/items/compound.rs | holder; flow compared in parity-audit-2026-12-22-round2 Extra: item compound |
| `actor/request/EnchantItemAttributeRequest.java` | 73 | audited | game_loop/items/attributes.rs | holder; flow compared in parity-audit-2026-12-22-round2 §3 Attributes |
| `actor/request/EnchantItemRequest.java` | 84 | audited | model/components/commerce.rs | holder; its flow compared in parity-audit-2026-12-22 §A Enchanting |
| `actor/request/PartyRequest.java` | 64 | audited | game_loop/party/ | parity-audit-2026-12-22 §C Party (invite timers) |
| `actor/request/PrimeShopRequest.java` | 36 | n/a |  | prime shop: config-disabled (SCOPE.md) |
| `actor/request/RewardRequest.java` | 40 | audited, round 17 | game_loop/clans/mission.rs, model/components/social.rs | parity-audit-2026-12-24-round17-economy-leftovers §9.1 (300 ms lock F) |
| `actor/request/SayuneRequest.java` | 152 | audited, round 17 | game_loop/space/sayune.rs | parity-audit-2026-12-24-round17-economy-leftovers §9.2 |
| `actor/request/ShapeShiftingItemRequest.java` | 78 | audited, round 17 | model/components/commerce.rs | parity-audit-2026-12-24-round17-economy-leftovers §9.2 |

### `actor/stat`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `actor/stat/ControllableAirShipStat.java` | 48 | audited, round 17 | game_loop/space/airships.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §2 |
| `actor/stat/CreatureStat.java` | 1271 | audited, round 8 | model/components/stats.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `actor/stat/DoorStat.java` | 55 | audited, round 17 | game_loop/npc/doors.rs (`door_max_hp`), game_loop/siege/treasury.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §1 |
| `actor/stat/NpcStat.java` | 49 | audited, round 13 | game_loop/npc.rs | parity-audit-2026-12-23-round13-npc-world §5 |
| `actor/stat/PetStat.java` | 182 | audited | game_loop/servitor/exp.rs | parity-audit-2026-12-22-round2 pets §3 and Compared (addExpAndSp, hunger halving) |
| `actor/stat/PlayableStat.java` | 275 | audited | game_loop/servitor/exp.rs, game_loop/combat/death/progression.rs | parity-audit-2026-12-22-round2 pets §3.6–3.7; parity-audit-2026-12-24-round14-summons-pets §7 (the pet side; the player side is PlayerStat's) |
| `actor/stat/PlayerStat.java` | 762 | audited | game_loop/combat/death/progression.rs, game_loop/character/vitality.rs, model/inventory.rs | audited, round 10 (parity-audit-2026-12-23-round10-player-a §5: addExp and its karma, addExpAndSp, removeExpAndSp, addSp, vitality get/set/update and the exp/sp bonus multipliers, talisman/brooch/agathion slots, canEquipCloak); addLevel (parity-checked). Not reached: the 50 ms onRecalculateStats debounce, setStartingExp (bot report off) |
| `actor/stat/StaticObjectStat.java` | 43 | n/a |  | fixed-level override; the port keeps no stat object for static objects |
| `actor/stat/SummonStat.java` | 66 | audited | model/npc_stats.rs | parity-audit-2026-12-24-round14-summons-pets §7 |
| `actor/stat/VehicleStat.java` | 55 | n/a | model/boat.rs | speed holder; the port keeps the speeds on the vehicle |

### `actor/status`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `actor/status/AttackableStatus.java` | 84 | audited, round 9 | game_loop/combat/damage/npc_receive.rs | parity-audit-2026-12-23-round9-hp-npc §3.3 |
| `actor/status/CreatureStatus.java` | 428 | partial | game_loop/stats/regen.rs, game_loop/combat/damage.rs | audited, round 9 (parity-audit-2026-12-23-round9-hp-npc §4). Not reached: NPC MP-only regen StatusUpdate. Left: regen task phase |
| 5 files: DoorStatus, FolkStatus, NpcStatus, PetStatus, PlayableStatus | 278 | audited, round 9 | game_loop/combat/damage.rs, data/npc_data.rs | parity-audit-2026-12-23-round9-hp-npc §2-3 |
| `actor/status/PlayerStatus.java` | 442 | partial | game_loop/combat/damage/player_receive.rs, game_loop/combat/duel.rs | audited, round 9 (parity-audit-2026-12-23-round9-hp-npc §1); parity-audit-2026-12-22-round2 pets 2 (transfer-damage rounding). Not reached: the olympiad branch at 0 HP. Left: attacker ACTIVE/ActionFailed and disableAllSkills on a duel defeat |
| `actor/status/SiegeFlagStatus.java` | 55 | audited, round 9 | game_loop/combat/damage.rs | parity-audit-2026-12-23-round9-hp-npc §3.4 (round 8 F16) |
| `actor/status/StaticObjectStatus.java` | 37 | audited, round 9 | game_loop/combat/damage.rs | parity-audit-2026-12-23-round9-hp-npc §3.4 |
| `actor/status/SummonStatus.java` | 130 | audited, round 9 | game_loop/combat/damage.rs | parity-audit-2026-12-23-round9-hp-npc §2 |

### `actor/tasks/attackable`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `actor/tasks/attackable/CommandChannelTimer.java` | 54 | audited, round 13 | game_loop/combat/damage/npc_receive.rs | parity-audit-2026-12-23-round13-npc-world §7. Earlier: command-channel loot claim |
| `actor/tasks/attackable/OnKillNotifyTask.java` | 49 | n/a |  | no caller in Java (dead code) |

### `actor/tasks/creature`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `actor/tasks/creature/NotifyAITask.java` | 45 | audited, round 13 | game_loop/npc/ai/ | parity-audit-2026-12-23-round13-npc-world §7. Earlier: AI READY_TO_ACT / ARRIVED_REVALIDATE timing |

### `actor/tasks/npc`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `actor/tasks/npc/MpRewardTask.java` | 75 | audited, round 13 | game_loop/npc/mp_reward.rs | parity-audit-2026-12-23-round13-npc-world §7 |

### `actor/tasks/npc/trap`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `actor/tasks/npc/trap/TrapTask.java` | 75 | audited | game_loop/skills/trap.rs | parity-audit-2026-12-23-round13-skill-objects §2 |
| `actor/tasks/npc/trap/TrapTriggerTask.java` | 48 | audited | scheduler.rs | parity-audit-2026-12-23-round13-skill-objects §2 |
| `actor/tasks/npc/trap/TrapUnsummonTask.java` | 39 | audited | scheduler.rs | parity-audit-2026-12-23-round13-skill-objects §2 |

### `actor/tasks/npc/walker`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `actor/tasks/npc/walker/ArrivedTask.java` | 45 | audited, round 13 | game_loop/npc/walkers.rs | parity-audit-2026-12-23-round13-npc-world §7 |

### `actor/tasks/player`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `actor/tasks/player/DismountTask.java` | 42 | audited, round 17 | game_loop/admin/mounts.rs (`handle_no_landing_dismount`) | parity-audit-2026-12-24-round17-vehicles-doors-misc §7 |
| `actor/tasks/player/FameTask.java` | 59 | audited, round 16 | game_loop/siege.rs | parity-audit-2026-12-24-round16-castles-forts §8. Left: UserInfo also to onlookers |
| `actor/tasks/player/FlyMoveStartTask.java` | 57 | audited, round 17 | game_loop/space/sayune.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §7 |
| `actor/tasks/player/HennaDurationTask.java` | 47 | audited | game_loop/character/henna.rs | parity-audit-2026-12-22-round2 status (timed dye comes off online) |
| `actor/tasks/player/IllegalPlayerActionTask.java` | 119 | audited, round 17 | game_loop/moderation/punishment.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §7 |
| `actor/tasks/player/InventoryEnableTask.java` | 42 | audited, round 12 (parity-audit-2026-12-23-round12-items-a) | scheduler.rs, game_loop/character/inventory.rs | matches |
| `actor/tasks/player/PetFeedTask.java` | 121 | audited | game_loop/admin/mounts.rs, scheduler.rs | parity-audit-2026-12-24-round14-summons-pets §8 |
| `actor/tasks/player/RecoBonusTaskEnd.java` | 43 | n/a |  | no caller in Java (dead code) |
| `actor/tasks/player/RecoGiveTask.java` | 58 | audited, round 17 | game_loop/character/reco.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §7 |
| `actor/tasks/player/RentPetTask.java` | 42 | n/a |  | startRentPet has no caller in Java (dead code) |
| `actor/tasks/player/ResetChargesTask.java` | 42 | audited | game_loop/skills/effects/charges.rs | parity-audit-2026-12-23-round13-skill-objects §5 |
| `actor/tasks/player/ResetSoulsTask.java` | 42 | audited | game_loop/skills/effects/souls.rs | parity-audit-2026-12-23-round13-skill-objects §5 |
| `actor/tasks/player/SitDownTask.java` | 43 | audited | game_loop/character/sit_stand.rs | parity-checked (sit/stand 2.5 s guard) |
| `actor/tasks/player/StandUpTask.java` | 48 | audited | game_loop/character/sit_stand.rs | parity-checked (sit/stand 2.5 s guard) |
| `actor/tasks/player/TeleportTask.java` | 44 | audited, round 17 | game_loop/moderation/punishment.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §7. Left: JailZone keep-in teleports at once (zone unit) |
| `actor/tasks/player/TeleportWatchdogTask.java` | 44 | audited, round 17 | game_loop/combat/death/restart.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §7 |
| `actor/tasks/player/WarnUserTakeBreakTask.java` | 54 | audited, round 17 | game_loop/character/take_break.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §7 |
| `actor/tasks/player/WaterTask.java` | 55 | audited, round 17 | game_loop/space/water.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §7 |

### `actor/templates`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `actor/templates/CreatureTemplate.java` | 611 | audited, round 13 | data/npc_data.rs, data/player_template.rs | parity-audit-2026-12-23-round13-npc-world §5 |
| `actor/templates/CubicTemplate.java` | 149 | audited | data/cubic_data.rs, game_loop/skills/cubic.rs | parity-audit-2026-12-23-round13-skill-objects §1 |
| `actor/templates/DoorTemplate.java` | 248 | n/a | data/door_data.rs | data holder |
| `actor/templates/NpcTemplate.java` | 1401 | audited, round 13 | data/npc_data.rs | parity-audit-2026-12-23-round13-npc-world §5. Earlier: calculateDrops matches (parity-checked, drop_parity_tests) |
| `actor/templates/PlayerTemplate.java` | 230 | audited, round 13 | data/player_template.rs | parity-audit-2026-12-23-round13-npc-world §5 |

### `actor/transform`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `actor/transform/AdditionalItemHolder.java` | 38 | n/a | data/transform_data.rs | data holder / enum |
| `actor/transform/AdditionalSkillHolder.java` | 38 | n/a | data/transform_data.rs | data holder / enum |
| `actor/transform/Transform.java` | 508 | audited | data/transform_data.rs, game_loop/admin/transforms.rs | parity-audit-2026-12-23-round13-skill-objects §4. Left: NPC transforms (no NPC transforms on the port) |
| `actor/transform/TransformLevelData.java` | 70 | n/a | data/transform_data.rs | data holder / enum |
| `actor/transform/TransformTemplate.java` | 339 | audited | data/transform_data.rs | parity-audit-2026-12-23-round13-skill-objects §4 |
| `actor/transform/TransformType.java` | 31 | n/a | data/transform_data.rs | data holder / enum |

### `alchemy`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `alchemy/AlchemyCraftData.java` | 108 | n/a | data/alchemy_data.rs | data holder |

### `announce`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `announce/Announcement.java` | 173 | audited | game_loop/upkeep/announcements.rs | parity-audit-2026-12-24-round15-quest-runtime-instances §4 |
| `announce/AnnouncementType.java` | 62 | n/a |  | plain enum |
| `announce/AutoAnnouncement.java` | 187 | audited | game_loop/upkeep/announcements.rs | parity-audit-2026-12-24-round15-quest-runtime-instances §4 |
| `announce/EventAnnouncement.java` | 112 | audited | game_loop/events/long_time_event.rs | the event's on-enter message; parity-audit-2026-12-24-round15-quest-runtime-instances §4 |
| `announce/IAnnouncement.java` | 45 | n/a |  | interface |

### `beautyshop`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `beautyshop/BeautyData.java` | 49 | n/a | data/beauty_shop.rs | data holder |
| `beautyshop/BeautyItem.java` | 73 | n/a | data/beauty_shop.rs | data holder |

### `buylist`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `buylist/Product.java` | 186 | audited, round 17 | data/buy_list_data.rs | parity-audit-2026-12-24-round17-economy-leftovers §6. Left: 60 s restock sweep cadence (BuyListTaskManager) |
| `buylist/ProductList.java` | 78 | n/a | data/buy_list_data.rs | data holder |

### `captcha`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `captcha/Captcha.java` | 208 | audited, round 17 | game_loop/moderation/captcha/ | parity-audit-2026-12-24-round17-player-holders §9.3; Captcha.ini off on this dist |
| `captcha/ImageData.java` | 34 | n/a |  | data holder |

### `clan`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `clan/Clan.java` | 2888 | audited, round 16 | model/clan.rs, game_loop/clans/ | parity-audit-2026-12-24-round16-clans §1, §3, §4 (reputation crossing, clan skills, setNewLeader, members, sub-pledges, store/restore). Earlier: parity-audit-2026-12-22 §C Clan, parity-audit-2026-12-22-round2 chat 4, round14-clan-admin (crests, ranks, ally/clan join conditions), round12-items-a (warehouse). Left: sub-pledge skill rows, expired penalties not zeroed at restore |
| `clan/ClanAccess.java` | 57 | audited | model/clan.rs | parity-audit-2026-12-22-round2 clan halls Compared (privilege ordinals) |
| `clan/ClanInfo.java` | 49 | n/a |  | data holder |
| `clan/ClanMember.java` | 974 | audited, round 16 | model/clan.rs | parity-audit-2026-12-24-round16-clans §2 (calculatePledgeClass), §4 |
| `clan/ClanPrivileges.java` | 182 | audited, round 16 | model/clan.rs | parity-audit-2026-12-24-round16-clans §3.1, §4.3 |
| `clan/ClanWar.java` | 347 | audited, round 16 | game_loop/clans/wars.rs | parity-audit-2026-12-24-round16-clans §5. Earlier: parity-audit-2026-12-22 §C Clan (level, costs, mutual) |
| `clan/Crest.java` | 51 | n/a | world.rs | data holder |

### `clan/entry`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `clan/entry/PledgeApplicantInfo.java` | 104 | n/a | game_loop/clans/recruit.rs | data holder |
| `clan/entry/PledgeRecruitInfo.java` | 115 | n/a | game_loop/clans/recruit.rs | data holder |
| `clan/entry/PledgeWaitingInfo.java` | 96 | n/a | game_loop/clans/recruit.rs | data holder |

### `clan/enums`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `clan/enums/ClanEntryStatus.java` | 29 | n/a | network/server_packets/clan.rs | plain enum |
| `clan/enums/ClanHallGrade.java` | 45 | n/a | scripts/ai/others/clan_hall_auctioneer.rs | plain enum |
| `clan/enums/ClanHallType.java` | 42 | n/a | game_loop/clans/hall_auction.rs | plain enum |
| `clan/enums/ClanWarState.java` | 34 | n/a | model/clan.rs | plain enum |
| `clan/enums/CrestType.java` | 53 | n/a | model/clan.rs | plain enum |

### `clientstrings`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| 4 files: Builder, BuilderContainer, BuilderObject, BuilderText | 294 | n/a | crates/commons/src/system_messages/ | Java's client-string formatter; the port renders text in commons |

### `commission`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `commission/CommissionItem.java` | 144 | audited | model/commission.rs | parity-audit-2026-12-23-round4-auction §1 and Compared |
| `commission/CommissionItemType.java` | 122 | audited | network/server_packets/commission.rs | parity-audit-2026-12-23-round4-auction Compared (leaf categories) |
| `commission/CommissionTreeType.java` | 116 | audited | model/commission.rs | parity-audit-2026-12-23-round4-auction Compared (tree categories) |

### `conditions`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `conditions/Condition.java` | 153 | audited, round 12 | data/item_cond.rs, game_loop/items/conditions.rs | parity-audit-2026-12-23-round12-items-b §2 |
| `conditions/ConditionCategoryType.java` | 52 | audited, round 12 | data/item_cond.rs, game_loop/items/conditions.rs | parity-audit-2026-12-23-round12-items-b §2 |
| `conditions/ConditionChangeWeapon.java` | 76 | n/a |  | built only by DocumentBase, and no item on this dist uses it (item_cond.rs parses what stats/items uses) |
| `conditions/ConditionGameChance.java` | 50 | n/a |  | built only by DocumentBase, and no item on this dist uses it (item_cond.rs parses what stats/items uses) |
| `conditions/ConditionGameTime.java` | 50 | n/a |  | built only by DocumentBase, and no item on this dist uses it (item_cond.rs parses what stats/items uses) |
| `conditions/ConditionInventory.java` | 46 | n/a |  | no reference in Java outside the package (dead code) |
| `conditions/ConditionItemId.java` | 49 | n/a |  | no reference in Java outside the package (dead code) |
| `conditions/ConditionListener.java` | 33 | n/a |  | no reference in Java outside the package (dead code) |
| 4 files: ConditionLogicAnd, ConditionLogicNot, ConditionLogicOr, ConditionMaximumVitalityPoints | 293 | audited, round 12 | data/item_cond.rs, game_loop/items/conditions.rs | parity-audit-2026-12-23-round12-items-b §2 |
| `conditions/ConditionMinDistance.java` | 47 | n/a |  | built only by DocumentBase, and no item on this dist uses it (item_cond.rs parses what stats/items uses) |
| `conditions/ConditionMinimumVitalityPoints.java` | 51 | audited, round 12 | data/item_cond.rs, game_loop/items/conditions.rs | parity-audit-2026-12-23-round12-items-b §2 |
| `conditions/ConditionPlayerActiveEffectId.java` | 63 | n/a |  | built only by DocumentBase, and no item on this dist uses it (item_cond.rs parses what stats/items uses) |
| `conditions/ConditionPlayerActiveSkillId.java` | 64 | n/a |  | built only by DocumentBase, and no item on this dist uses it (item_cond.rs parses what stats/items uses) |
| `conditions/ConditionPlayerAgathionId.java` | 48 | n/a |  | built only by DocumentBase, and no item on this dist uses it (item_cond.rs parses what stats/items uses) |
| `conditions/ConditionPlayerBaseStats.java` | 90 | n/a |  | no reference in Java outside the package (dead code) |
| `conditions/ConditionPlayerCallPc.java` | 78 | n/a |  | built only by DocumentBase, and no item on this dist uses it (item_cond.rs parses what stats/items uses) |
| `conditions/ConditionPlayerCanCreateBase.java` | 109 | n/a |  | built only by DocumentBase, and no item on this dist uses it (item_cond.rs parses what stats/items uses) |
| `conditions/ConditionPlayerCanCreateOutpost.java` | 88 | n/a |  | no reference in Java outside the package (dead code) |
| 14 files: ConditionPlayerCanEscape, ConditionPlayerCanRefuelAirship, ConditionPlayerCanResurrect, ConditionPlayerCanSummonPet, ConditionPlayerCanSummonServitor, ConditionPlayerCanSummonSiegeGolem, ConditionPlayerCanSweep, ConditionPlayerCanSwitchSubclass, ConditionPlayerCanTakeCastle, ConditionPlayerCanTakeFort, ConditionPlayerCanTransform, ConditionPlayerCanUntransform, ConditionPlayerCharges, ConditionPlayerCheckAbnormal | 1068 | n/a |  | built only by DocumentBase, and no item on this dist uses it (item_cond.rs parses what stats/items uses) |
| `conditions/ConditionPlayerClassIdRestriction.java` | 50 | audited, round 12 | data/item_cond.rs, game_loop/items/conditions.rs | parity-audit-2026-12-23-round12-items-b §2; §2.2 fixed |
| `conditions/ConditionPlayerCloakStatus.java` | 48 | audited, round 12 | data/item_cond.rs, game_loop/items/conditions.rs | parity-audit-2026-12-23-round12-items-b §2 |
| `conditions/ConditionPlayerCp.java` | 48 | n/a |  | built only by DocumentBase, and no item on this dist uses it (item_cond.rs parses what stats/items uses) |
| `conditions/ConditionPlayerDualclass.java` | 46 | n/a |  | built only by DocumentBase, and no item on this dist uses it (item_cond.rs parses what stats/items uses) |
| 4 files: ConditionPlayerFlyMounted, ConditionPlayerHasCastle, ConditionPlayerHasClanHall, ConditionPlayerHasFort | 248 | audited, round 12 | data/item_cond.rs, game_loop/items/conditions.rs | parity-audit-2026-12-23-round12-items-b §2; §2.3 fixed, §2.1 fixed |
| 7 files: ConditionPlayerHasFreeSummonPoints, ConditionPlayerHasFreeTeleportBookmarkSlots, ConditionPlayerHasPet, ConditionPlayerHasSummon, ConditionPlayerHp, ConditionPlayerImmobile, ConditionPlayerInInstance | 373 | n/a |  | built only by DocumentBase, and no item on this dist uses it (item_cond.rs parses what stats/items uses) |
| `conditions/ConditionPlayerInsideZoneId.java` | 57 | audited, round 12 | data/item_cond.rs, game_loop/items/conditions.rs | parity-audit-2026-12-23-round12-items-b §2 |
| `conditions/ConditionPlayerInstanceId.java` | 59 | audited, round 12 | data/item_cond.rs, game_loop/items/conditions.rs | parity-audit-2026-12-23-round12-items-b §2 |
| `conditions/ConditionPlayerInvSize.java` | 52 | n/a |  | built only by DocumentBase, and no item on this dist uses it (item_cond.rs parses what stats/items uses) |
| `conditions/ConditionPlayerIsClanLeader.java` | 55 | audited, round 12 | data/item_cond.rs, game_loop/items/conditions.rs | parity-audit-2026-12-23-round12-items-b §2 |
| `conditions/ConditionPlayerIsHero.java` | 55 | audited, round 12 | data/item_cond.rs, game_loop/items/conditions.rs | parity-audit-2026-12-23-round12-items-b §2 |
| `conditions/ConditionPlayerIsInCombat.java` | 42 | audited, round 12 | model/equip_conditions.rs, data/skill_data/build/stats.rs | parity-audit-2026-12-23-round12-items-b §2; §2.6 J left |
| `conditions/ConditionPlayerIsOnSide.java` | 51 | audited, round 12 | data/item_cond.rs, game_loop/items/conditions.rs | parity-audit-2026-12-23-round12-items-b §2 |
| `conditions/ConditionPlayerIsPvpFlagged.java` | 51 | n/a |  | built only by DocumentBase, and no item on this dist uses it (item_cond.rs parses what stats/items uses) |
| `conditions/ConditionPlayerLandingZone.java` | 46 | n/a |  | built only by DocumentBase, and no item on this dist uses it (item_cond.rs parses what stats/items uses) |
| `conditions/ConditionPlayerLevel.java` | 45 | audited, round 12 | data/item_cond.rs, game_loop/items/conditions.rs | parity-audit-2026-12-23-round12-items-b §2 |
| `conditions/ConditionPlayerLevelRange.java` | 45 | audited, round 12 | data/item_cond.rs, game_loop/items/conditions.rs | parity-audit-2026-12-23-round12-items-b §2 |
| `conditions/ConditionPlayerMp.java` | 48 | n/a |  | built only by DocumentBase, and no item on this dist uses it (item_cond.rs parses what stats/items uses) |
| `conditions/ConditionPlayerPkCount.java` | 55 | audited, round 12 | data/item_cond.rs, game_loop/items/conditions.rs | parity-audit-2026-12-23-round12-items-b §2 |
| `conditions/ConditionPlayerPledgeClass.java` | 62 | audited, round 12 | data/item_cond.rs, game_loop/items/conditions.rs | parity-audit-2026-12-23-round12-items-b §2 |
| `conditions/ConditionPlayerRace.java` | 53 | audited, round 12 | data/item_cond.rs, game_loop/items/conditions.rs | parity-audit-2026-12-23-round12-items-b §2 |
| `conditions/ConditionPlayerRangeFromNpc.java` | 65 | n/a |  | built only by DocumentBase, and no item on this dist uses it (item_cond.rs parses what stats/items uses) |
| `conditions/ConditionPlayerRangeFromSummonedNpc.java` | 65 | n/a |  | built only by DocumentBase, and no item on this dist uses it (item_cond.rs parses what stats/items uses) |
| `conditions/ConditionPlayerServitorNpcId.java` | 78 | n/a |  | built only by DocumentBase, and no item on this dist uses it (item_cond.rs parses what stats/items uses) |
| `conditions/ConditionPlayerSex.java` | 56 | audited, round 12 | data/item_cond.rs, game_loop/items/conditions.rs | parity-audit-2026-12-23-round12-items-b §2 |
| `conditions/ConditionPlayerSiegeSide.java` | 55 | n/a |  | built only by DocumentBase, and no item on this dist uses it (item_cond.rs parses what stats/items uses) |
| `conditions/ConditionPlayerSouls.java` | 48 | n/a |  | built only by DocumentBase, and no item on this dist uses it (item_cond.rs parses what stats/items uses) |
| `conditions/ConditionPlayerState.java` | 111 | audited, round 12 | data/item_cond.rs, game_loop/items/conditions.rs | parity-audit-2026-12-23-round12-items-b §2 |
| `conditions/ConditionPlayerSubclass.java` | 55 | audited, round 12 | data/item_cond.rs, game_loop/items/conditions.rs | parity-audit-2026-12-23-round12-items-b §2 |
| `conditions/ConditionPlayerTransformationId.java` | 46 | n/a |  | built only by DocumentBase, and no item on this dist uses it (item_cond.rs parses what stats/items uses) |
| `conditions/ConditionPlayerVehicleMounted.java` | 50 | audited, round 12 | data/item_cond.rs, game_loop/items/conditions.rs | parity-audit-2026-12-23-round12-items-b §2 |
| `conditions/ConditionPlayerWeight.java` | 53 | n/a |  | built only by DocumentBase, and no item on this dist uses it (item_cond.rs parses what stats/items uses) |
| `conditions/ConditionSiegeZone.java` | 165 | audited, round 12 | data/item_cond.rs, game_loop/items/conditions.rs | parity-audit-2026-12-23-round12-items-b §2; §2.4 fixed, §2.5 left |
| `conditions/ConditionSlotItemId.java` | 62 | n/a |  | built only by DocumentBase, and no item on this dist uses it (item_cond.rs parses what stats/items uses) |
| `conditions/ConditionSlotItemType.java` | 59 | n/a |  | no reference in Java outside the package (dead code) |
| 8 files: ConditionTargetAbnormalType, ConditionTargetActiveEffectId, ConditionTargetActiveSkillId, ConditionTargetAggro, ConditionTargetCheckCrtEffect, ConditionTargetClassIdRestriction, ConditionTargetInvSize, ConditionTargetLevel | 431 | n/a |  | built only by DocumentBase, and no item on this dist uses it (item_cond.rs parses what stats/items uses) |
| `conditions/ConditionTargetLevelRange.java` | 50 | audited, round 12 | data/item_cond.rs, game_loop/items/conditions.rs | parity-audit-2026-12-23-round12-items-b §2 |
| `conditions/ConditionTargetMyPartyExceptMe.java` | 63 | n/a |  | built only by DocumentBase, and no item on this dist uses it (item_cond.rs parses what stats/items uses) |
| `conditions/ConditionTargetNone.java` | 42 | n/a |  | no reference in Java outside the package (dead code) |
| 7 files: ConditionTargetNpcId, ConditionTargetNpcType, ConditionTargetPlayable, ConditionTargetPlayer, ConditionTargetRace, ConditionTargetUsesWeaponKind, ConditionTargetWeight | 333 | n/a |  | built only by DocumentBase, and no item on this dist uses it (item_cond.rs parses what stats/items uses) |
| `conditions/ConditionUsingItemType.java` | 100 | audited, round 12 | model/equip_conditions.rs, data/skill_data/build/stats.rs | parity-audit-2026-12-23-round12-items-b §2 |
| `conditions/ConditionUsingMagicWeapon.java` | 50 | audited, round 12 | model/equip_conditions.rs, data/skill_data/build/stats.rs | parity-audit-2026-12-23-round12-items-b §2 |
| `conditions/ConditionUsingSkill.java` | 50 | n/a |  | built only by DocumentBase, and no item on this dist uses it (item_cond.rs parses what stats/items uses) |
| `conditions/ConditionUsingSlotType.java` | 52 | audited, round 12 | model/equip_conditions.rs, data/skill_data/build/stats.rs | parity-audit-2026-12-23-round12-items-b §2 |
| `conditions/ConditionUsingTwoHandWeapon.java` | 61 | audited, round 12 | model/equip_conditions.rs, data/skill_data/build/stats.rs | parity-audit-2026-12-23-round12-items-b §2 |
| `conditions/ConditionWithSkill.java` | 45 | n/a |  | built only by DocumentBase, and no item on this dist uses it (item_cond.rs parses what stats/items uses) |
| `conditions/ICondition.java` | 28 | n/a |  | interface |

### `cubic`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `cubic/Cubic.java` | 527 | audited | game_loop/skills/cubic.rs | parity-audit-2026-12-23-round13-skill-objects §1. Left: MagicSkillUse broadcast from the owner |
| `cubic/CubicSkill.java` | 110 | audited | game_loop/skills/cubic.rs, data/cubic_data.rs | parity-audit-2026-12-23-round13-skill-objects §1 |
| `cubic/CubicTargetType.java` | 28 | n/a | data/cubic_data.rs | plain enum |
| `cubic/ICubicConditionHolder.java` | 31 | n/a |  | interface |

### `cubic/conditions`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `cubic/conditions/HealthCondition.java` | 54 | audited | data/cubic_data.rs, game_loop/skills/cubic.rs | parity-audit-2026-12-23-round13-skill-objects §1 |
| `cubic/conditions/HpCondition.java` | 70 | audited | data/cubic_data.rs, game_loop/skills/cubic.rs | parity-audit-2026-12-23-round13-skill-objects §1 (read the owner, Java reads the target) |
| `cubic/conditions/ICubicCondition.java` | 29 | n/a |  | interface |
| `cubic/conditions/RangeCondition.java` | 40 | audited | data/cubic_data.rs, game_loop/skills/cubic.rs | parity-audit-2026-12-23-round13-skill-objects §1 |

### `effects`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `effects/AbstractEffect.java` | 181 | audited | model/skill.rs, game_loop/skills/effects/damage.rs | audited, round 9 (parity-audit-2026-12-23-round9-skill-runtime Compared) |
| `effects/EffectFlag.java` | 67 | audited | model/skill/effect_flag.rs | audited, round 9 (parity-audit-2026-12-23-round9-skill-runtime Compared); five flags with no bit are handler work (Not reached) |
| `effects/EffectTaskInfo.java` | 45 | n/a |  | data holder |
| `effects/EffectTickTask.java` | 64 | audited | game_loop/skills/effects/ticks.rs | audited, round 9 (parity-audit-2026-12-23-round9-skill-runtime §4.3, Compared) |
| `effects/EffectType.java` | 66 | partial | model/skill.rs | round 9 (parity-audit-2026-12-23-round9-skill-runtime): not reached, the enum mapping was not compared one by one |

### `ensoul`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `ensoul/EnsoulFee.java` | 75 | n/a | data/ensoul_data.rs | data holder |
| `ensoul/EnsoulOption.java` | 58 | n/a | data/ensoul_data.rs | data holder |
| `ensoul/EnsoulStone.java` | 56 | n/a | data/ensoul_data.rs | data holder |

### `events`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| 5 files: Containers, EventDispatcher, EventType, ListenerRegisterType, ListenersContainer | 966 | n/a | game_loop/quests/registry.rs | Java listener infrastructure; the port uses typed script hooks |

### `events/annotations`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| 9 files: Id, Ids, NpcLevelRange, NpcLevelRanges, Priority, Range, Ranges, RegisterEvent, RegisterType | 302 | n/a | game_loop/quests/registry.rs | Java listener infrastructure; the port uses typed script hooks |

### `events/holders`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| 4 files: IBaseEvent, OnDailyReset, OnDayNightChange, OnServerStart | 148 | n/a | game_loop/quests/registry.rs | event payload record (whether an event fires is a property of its call site) |

### `events/holders/actor/creature`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| 15 files: OnCreatureAttack, OnCreatureAttackAvoid, OnCreatureAttacked, OnCreatureDamageDealt, OnCreatureDamageReceived, OnCreatureDeath, OnCreatureHpChange, OnCreatureKilled, OnCreatureSee, OnCreatureSkillFinishCast, OnCreatureSkillUse, OnCreatureTeleport, OnCreatureTeleported, OnCreatureZoneEnter, OnCreatureZoneExit | 1059 | n/a | game_loop/quests/registry.rs | event payload record (whether an event fires is a property of its call site) |

### `events/holders/actor/npc`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| 19 files: OnAttackableAggroRangeEnter, OnAttackableAttack, OnAttackableFactionCall, OnAttackableHate, OnAttackableKill, OnNpcCanBeSeen, OnNpcDespawn, OnNpcEventReceived, OnNpcFirstTalk, OnNpcManorBypass, OnNpcMenuSelect, OnNpcMoveFinished, OnNpcMoveNodeArrived, OnNpcMoveRouteFinished, OnNpcSkillFinished, OnNpcSkillSee, OnNpcSpawn, OnNpcTeleport, OnNpcTeleportRequest | 1127 | n/a | game_loop/quests/registry.rs | event payload record (whether an event fires is a property of its call site) |

### `events/holders/actor/player`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| 61 files: OnPlayableExpChanged, OnPlayerAbilityPointsChanged, OnPlayerAugment, OnPlayerBypass, OnPlayerCallToChangeClass, OnPlayerChangeToAwakenedClass, OnPlayerChat, OnPlayerCheatDeath, OnPlayerClanCreate, OnPlayerClanDestroy, OnPlayerClanJoin, OnPlayerClanLeaderChange, OnPlayerClanLeft, OnPlayerClanLvlUp, OnPlayerClanWHItemAdd, OnPlayerClanWHItemDestroy, OnPlayerClanWHItemTransfer, OnPlayerCreate, OnPlayerDelete, OnPlayerDlgAnswer, OnPlayerFameChanged, OnPlayerFishing, OnPlayerHennaAdd, OnPlayerHennaRemove, OnPlayerItemAdd, OnPlayerItemDestroy, OnPlayerItemDrop, OnPlayerItemEquip, OnPlayerItemPickup, OnPlayerItemTransfer, OnPlayerItemUnequip, OnPlayerLevelChanged, OnPlayerLogin, OnPlayerLogout, OnPlayerMenteeAdd, OnPlayerMenteeLeft, OnPlayerMenteeRemove, OnPlayerMenteeStatus, OnPlayerMentorStatus, OnPlayerMoveRequest, OnPlayerPKChanged, OnPlayerPressTutorialMark, OnPlayerProfessionCancel, OnPlayerProfessionChange, OnPlayerPvPChanged, OnPlayerPvPKill, OnPlayerQuestAbort, OnPlayerQuestComplete, OnPlayerReputationChanged, OnPlayerRestore, OnPlayerSelect, OnPlayerSkillLearn, OnPlayerSocialAction, OnPlayerSubChange, OnPlayerSummonAgathion, OnPlayerSummonSpawn, OnPlayerSummonTalk, OnPlayerTakeHero, OnPlayerTransform, OnPlayerUnsummonAgathion, OnTrapAction | 3393 | n/a | game_loop/quests/registry.rs | event payload record (whether an event fires is a property of its call site) |

### `events/holders/ceremonyofchaos`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `events/holders/ceremonyofchaos/OnCeremonyOfChaosMatchResult.java` | 54 | n/a | game_loop/quests/registry.rs | event payload record (whether an event fires is a property of its call site) |

### `events/holders/clan`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `events/holders/clan/OnClanWarFinish.java` | 52 | n/a | game_loop/quests/registry.rs | event payload record (whether an event fires is a property of its call site) |
| `events/holders/clan/OnClanWarStart.java` | 52 | n/a | game_loop/quests/registry.rs | event payload record (whether an event fires is a property of its call site) |

### `events/holders/instance`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| 5 files: OnInstanceCreated, OnInstanceDestroy, OnInstanceEnter, OnInstanceLeave, OnInstanceStatusChange | 256 | n/a | game_loop/quests/registry.rs | event payload record (whether an event fires is a property of its call site) |

### `events/holders/item`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| 7 files: OnItemAttributeAdd, OnItemBypassEvent, OnItemCreate, OnItemEnchantAdd, OnItemSoulCrystalAdd, OnItemTalk, OnItemUse | 401 | n/a | game_loop/quests/registry.rs | event payload record (whether an event fires is a property of its call site) |

### `events/holders/olympiad`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `events/holders/olympiad/OnOlympiadMatchResult.java` | 60 | n/a | game_loop/quests/registry.rs | event payload record (whether an event fires is a property of its call site) |

### `events/holders/sieges`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| 5 files: OnCastleSiegeFinish, OnCastleSiegeOwnerChange, OnCastleSiegeStart, OnFortSiegeFinish, OnFortSiegeStart | 225 | n/a | game_loop/quests/registry.rs | event payload record (whether an event fires is a property of its call site) |

### `events/listeners`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| 6 files: AbstractEventListener, AnnotationEventListener, ConsumerEventListener, DummyEventListener, FunctionEventListener, RunnableEventListener | 355 | n/a | game_loop/quests/registry.rs | Java listener infrastructure; the port uses typed script hooks |

### `events/returns`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| 5 files: AbstractEventReturn, ChatFilterReturn, DamageReturn, LocationReturn, TerminateReturn | 276 | n/a | game_loop/quests/registry.rs | Java listener infrastructure; the port uses typed script hooks |

### `fishing`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `fishing/Fishing.java` | 487 | audited | game_loop/activities/fishing.rs | parity-audit-2026-12-23-round4-fishing (whole audit; Fishing.xml parsing in Compared) |
| `fishing/FishingBait.java` | 130 | audited | data/fishing_data.rs | parity-audit-2026-12-23-round4-fishing (whole audit; Fishing.xml parsing in Compared) |
| `fishing/FishingCatch.java` | 53 | audited | data/fishing_data.rs | parity-audit-2026-12-23-round4-fishing (whole audit; Fishing.xml parsing in Compared) |
| `fishing/FishingEndReason.java` | 40 | audited | network/server_packets/fishing.rs | parity-audit-2026-12-23-round4-fishing (whole audit; Fishing.xml parsing in Compared) |
| `fishing/FishingEndType.java` | 28 | audited | game_loop/activities/fishing.rs | parity-audit-2026-12-23-round4-fishing (whole audit; Fishing.xml parsing in Compared) |
| `fishing/FishingRod.java` | 60 | audited | data/fishing_data.rs | parity-audit-2026-12-23-round4-fishing (whole audit; Fishing.xml parsing in Compared) |

### `groups`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `groups/AbstractPlayerGroup.java` | 228 | audited, round 16 | game_loop/party/ | parity-audit-2026-12-24-round16-clans §7. Earlier: parity-audit-2026-12-22-round2 chat 4 |
| `groups/CommandChannel.java` | 262 | audited, round 16 | game_loop/party/command_channel.rs | parity-audit-2026-12-24-round16-clans §7 |
| `groups/Party.java` | 1260 | audited | model/party.rs, game_loop/party/ | parity-audit-2026-12-22 §A Exp (party exp) and §C Party (invite chain, timers, disband, leader, oust, loot rule, adena split) + parity-checked |
| `groups/PartyDistributionType.java` | 79 | audited | model/party.rs | parity-audit-2026-12-22 §C Party (loot rule) |
| `groups/PartyExpType.java` | 33 | n/a |  | plain enum |
| `groups/PartyMessageType.java` | 32 | n/a |  | plain enum |

### `groups/matching`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `groups/matching/CommandChannelMatchingRoom.java` | 143 | audited, round 16 | game_loop/party/rooms.rs | parity-audit-2026-12-24-round16-clans §8 |
| `groups/matching/MatchingMemberType.java` | 31 | n/a | model/matching_room.rs | plain enum |
| `groups/matching/MatchingRoom.java` | 208 | audited, round 16 | model/matching_room.rs, game_loop/party/rooms.rs | parity-audit-2026-12-24-round16-clans §8; round15-party-window-rooms §2 |
| `groups/matching/MatchingRoomHistory.java` | 46 | n/a |  | data holder |
| `groups/matching/MatchingRoomType.java` | 26 | n/a | model/matching_room.rs | plain enum |
| `groups/matching/PartyMatchingRoom.java` | 140 | audited, round 16 | game_loop/party/rooms.rs | parity-audit-2026-12-24-round16-clans §8; round15-party-window-rooms §2 |
| `groups/matching/PartyMatchingRoomLevelType.java` | 27 | n/a | model/matching_room.rs | plain enum |

### `html`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| 6 files: IBodyHandler, IBypassFormatter, IHtmlStyle, IPageHandler, PageBuilder, PageResult | 290 | n/a | game_loop/admin/ | Java HTML paging helpers for admin pages; the port has its own |

### `html/formatters`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `html/formatters/BypassParserFormatter.java` | 33 | n/a | game_loop/admin/ | Java HTML paging helpers for admin pages; the port has its own |
| `html/formatters/DefaultFormatter.java` | 33 | n/a | game_loop/admin/ | Java HTML paging helpers for admin pages; the port has its own |

### `html/pagehandlers`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `html/pagehandlers/DefaultPageHandler.java` | 73 | n/a | game_loop/admin/ | Java HTML paging helpers for admin pages; the port has its own |
| `html/pagehandlers/NextPrevPageHandler.java` | 55 | n/a | game_loop/admin/ | Java HTML paging helpers for admin pages; the port has its own |

### `html/styles`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `html/styles/ButtonsStyle.java` | 61 | n/a | game_loop/admin/ | Java HTML paging helpers for admin pages; the port has its own |
| `html/styles/DefaultStyle.java` | 48 | n/a | game_loop/admin/ | Java HTML paging helpers for admin pages; the port has its own |

### `instancezone`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `instancezone/Instance.java` | 1381 | audited | game_loop/space/instances.rs, game_loop/quests/ctx_instance.rs | parity-audit-2026-12-22 §C Instances (enter, persistence, countdowns, exits, logout timer, re-entry, eject); parity-audit-2026-12-24-round15-quest-runtime-instances §6 (spawn groups, doors, params, broadcast helpers). Left: spawnGroup returns only this call's NPCs; the ON_INSTANCE_CREATED/DESTROY/STATUS_CHANGE listeners live in each script |
| `instancezone/InstanceReenterType.java` | 27 | n/a | data/instance_data.rs | plain enum |
| `instancezone/InstanceRemoveBuffType.java` | 28 | n/a | data/instance_data.rs | plain enum |
| `instancezone/InstanceTeleportType.java` | 28 | n/a | data/instance_data.rs | plain enum |
| `instancezone/InstanceTemplate.java` | 811 | audited | data/instance_data.rs | parity-audit-2026-12-22 §C Instances (entry conditions, re-enter); parity-audit-2026-12-24-round15-quest-runtime-instances §7. Left: `<time eject>`, `allowPlayerSummon`, `<rates>`, RANDOM exit and WHITELIST/BLACKLIST buff removal are not read (no dist template has them) |

### `instancezone/conditions`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| 14 files: Condition, ConditionCommandChannel, ConditionCommandChannelLeader, ConditionDistance, ConditionGroupMax, ConditionGroupMin, ConditionHasResidence, ConditionItem, ConditionLevel, ConditionNoParty, ConditionParty, ConditionPartyLeader, ConditionQuest, ConditionReenter | 870 | audited | game_loop/space/instances.rs | parity-audit-2026-12-22 §C Instances / parity-checked (entry conditions match) |

### `interfaces`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| 5 files: ILocational, IParameterized, IPositionable, ITerritorized, IUpdateTypeComponent | 249 | n/a |  | interface |

### `item`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `item/Armor.java` | 101 | audited, round 12 (parity-audit-2026-12-23-round12-items-a) | data/item_data/ | matches |
| `item/EtcItem.java` | 161 | audited, round 12 (parity-audit-2026-12-23-round12-items-a) | data/item_data/template.rs | matches |
| `item/Henna.java` | 185 | audited | data/henna_data.rs | parity-audit-2026-12-22-round2 §3 Hennas |
| `item/ItemTemplate.java` | 1078 | audited, round 12 | data/item_data/template.rs | parity-audit-2026-12-23-round12-items-b §3 (pet held to the owner's Olympiad/event, fixed; `enchanted` default left, unreachable); earlier: checkCondition hero/restricted items (parity-audit-2026-12-23-round3), getCrystalCount (parity-audit-2026-12-22 Enchanting) |
| `item/WarehouseItem.java` | 306 | n/a |  | packet view of an Item |
| `item/Weapon.java` | 339 | audited, round 12 (parity-audit-2026-12-23-round12-items-a) | data/item_data/, game_loop/items/item_skills.rs | matches (applyConditionalSkills, ranged reuse default) |

### `item/appearance`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `item/appearance/AppearanceHandType.java` | 27 | n/a | data/appearance_data.rs | data holder / enum |
| `item/appearance/AppearanceHolder.java` | 82 | n/a | data/appearance_data.rs | data holder / enum |
| `item/appearance/AppearanceMagicType.java` | 27 | n/a | data/appearance_data.rs | data holder / enum |
| `item/appearance/AppearanceStone.java` | 566 | audited, round 17 | game_loop/items/appearance.rs, data/appearance_data.rs | parity-audit-2026-12-24-round17-economy-leftovers §8. Left: isCrafting() busy gate (unreachable) |
| `item/appearance/AppearanceTargetType.java` | 29 | n/a | data/appearance_data.rs | data holder / enum |
| `item/appearance/AppearanceType.java` | 29 | n/a | data/appearance_data.rs | data holder / enum |

### `item/auction`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `item/auction/AuctionDateGenerator.java` | 131 | audited | model/item_auction.rs | parity-audit-2026-12-23-round4-auction §2–5 |
| `item/auction/AuctionItem.java` | 87 | audited | data/item_auction_data.rs | parity-audit-2026-12-23-round4-auction §2–5 |
| `item/auction/ItemAuction.java` | 551 | audited | game_loop/items/item_auction.rs | parity-audit-2026-12-23-round4-auction §2–5 |
| `item/auction/ItemAuctionBid.java` | 65 | audited | model/item_auction.rs | parity-audit-2026-12-23-round4-auction §2–5 |
| `item/auction/ItemAuctionExtendState.java` | 29 | audited | model/item_auction.rs | parity-audit-2026-12-23-round4-auction §2–5 |
| `item/auction/ItemAuctionInstance.java` | 630 | audited | game_loop/items/item_auction.rs | parity-audit-2026-12-23-round4-auction §2–5 |
| `item/auction/ItemAuctionState.java` | 52 | audited | model/item_auction.rs | parity-audit-2026-12-23-round4-auction §2–5 |

### `item/combination`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `item/combination/CombinationItem.java` | 65 | n/a | data/combination_items.rs | data holder (compound flow compared in parity-audit-2026-12-22-round2 Extra) |
| `item/combination/CombinationItemReward.java` | 38 | n/a | data/combination_items.rs | data holder (compound flow compared in parity-audit-2026-12-22-round2 Extra) |
| `item/combination/CombinationItemType.java` | 26 | n/a | data/combination_items.rs | data holder (compound flow compared in parity-audit-2026-12-22-round2 Extra) |

### `item/enchant`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `item/enchant/AbstractEnchantItem.java` | 216 | audited, round 17 | data/enchant_data.rs | parity-audit-2026-12-24-round17-economy-leftovers §2.1, §2.3 (enchant limit F) |
| `item/enchant/EnchantItemGroup.java` | 99 | audited, round 17 | data/enchant_data.rs | parity-audit-2026-12-24-round17-economy-leftovers §2.3 |
| `item/enchant/EnchantRateItem.java` | 99 | audited, round 17 | data/enchant_data.rs | parity-audit-2026-12-24-round17-economy-leftovers §2.3 |
| `item/enchant/EnchantResultType.java` | 27 | n/a |  | plain enum |
| `item/enchant/EnchantScroll.java` | 228 | audited, round 17 | data/enchant_data.rs | parity-audit-2026-12-24-round17-economy-leftovers §2.2–2.3 (altScrollGroupId F). Left: attribute-crystal safe scrolls (no dist item) |
| `item/enchant/EnchantScrollGroup.java` | 84 | audited, round 17 | data/enchant_data.rs | parity-audit-2026-12-24-round17-economy-leftovers §2.3 |
| `item/enchant/EnchantSupportItem.java` | 64 | audited, round 17 | data/item_data/kinds.rs | parity-audit-2026-12-24-round17-economy-leftovers §2.3. Left: down supports (no dist item) |

### `item/enchant/attribute`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `item/enchant/attribute/AttributeHolder.java` | 60 | n/a | model/attributes.rs | data holder |

### `item/enums`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `item/enums/BodyPart.java` | 231 | audited, round 12 (parity-audit-2026-12-23-round12-items-a) | model/inventory/paperdoll.rs | matches |
| `item/enums/BroochJewel.java` | 90 | audited, round 12 (parity-audit-2026-12-23-round12-items-a) | model/brooch_jewel.rs | J: updateActiveBroochJewel's `i > 0` skips Ruby Lv1; the port counts it |
| `item/enums/ElementalItemType.java` | 46 | n/a | data/elemental_attribute_data.rs | data holder / enum |
| `item/enums/ItemGrade.java` | 74 | n/a | network/user_info.rs | data holder / enum |
| `item/enums/ItemLocation.java` | 37 | n/a | model/inventory.rs | data holder / enum |
| `item/enums/ItemProcessType.java` | 45 | n/a | game_loop/combat/death/rewards.rs | data holder / enum |
| `item/enums/ItemSkillType.java` | 30 | n/a | game_loop/items/item_skills.rs | data holder / enum |
| `item/enums/ShotType.java` | 46 | n/a | model.rs | data holder / enum |
| `item/enums/SpecialItemType.java` | 54 | n/a | game_loop/commerce/multisell.rs | data holder / enum |

### `item/holders`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `item/holders/AgathionSkillHolder.java` | 72 | n/a | data/agathion_data.rs | data holder / enum |
| `item/holders/ArmorsetSkillHolder.java` | 86 | n/a | game_loop/items/armor_sets.rs | data holder / enum |
| `item/holders/DropProtection.java` | 109 | audited, round 17 | game_loop/items/ground_items.rs | parity-audit-2026-12-24-round17-economy-leftovers §3 (F: party-only 15 s lock on every NPC drop) |
| `item/holders/ExtractableProduct.java` | 83 | n/a | data/item_data/template.rs | data holder / enum |
| `item/holders/ExtractableProductItem.java` | 54 | n/a | model/skill/effects.rs | data holder / enum |
| `item/holders/InitialEquipment.java` | 42 | n/a |  | data holder / enum |
| `item/holders/ItemChanceHolder.java` | 117 | n/a |  | data holder |
| `item/holders/ItemEnchantHolder.java` | 78 | n/a |  | data holder / enum |
| `item/holders/ItemHolder.java` | 79 | n/a | config/champion.rs | data holder / enum |
| `item/holders/ItemInfo.java` | 479 | audited, round 17 | network/enter_world.rs, network/trade.rs | parity-audit-2026-12-24-round17-economy-leftovers §4 (Product row F). Left: available byte / trade-row variant in other packets |
| `item/holders/ItemPointHolder.java` | 53 | n/a |  | data holder / enum |
| `item/holders/ItemSkillHolder.java` | 57 | n/a | data/item_data/template.rs | data holder / enum |
| `item/holders/PetItemHolder.java` | 37 | n/a | game_loop/items/etc_item.rs | data holder / enum |
| `item/holders/PremiumItem.java` | 54 | n/a | model/components/social.rs | data holder / enum |
| `item/holders/RestorationItemHolder.java` | 60 | n/a | model/skill/effects.rs | data holder / enum |
| `item/holders/UniqueItemHolder.java` | 48 | n/a |  | data holder / enum |

### `item/instance`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `item/instance/Item.java` | 2876 | partial | model/inventory.rs, model/inventory/contents.rs, game_loop/items/{item_mana,life_time,item_lock,ground_items,conditions}.rs | parity-audit-2026-12-23-round12-items-b §1, §4: isAvailable on the item row, new shadow items' mana, pickup closing a MaintainEnchantment multisell (fixed); left: the stuck `_consumingMana` (J, task-manager batch), visual-id race filter on the row, restore of attributes for non-equipables. Not reached: setEnchantLevel's agathion swap, rune passive skills, visual-set skills, dropMe geodata, lazy DB update. Earlier: augmented drops (parity-audit-2026-12-22-round2), crystal count (parity-audit-2026-12-22), hero items (parity-audit-2026-12-23-round3) |

### `item/type`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `item/type/ActionType.java` | 53 | n/a | data/item_data/kinds.rs | data holder / enum |
| `item/type/ArmorType.java` | 55 | n/a | data/item_data/kinds.rs | data holder / enum |
| `item/type/CrystalType.java` | 117 | audited, round 12 (parity-audit-2026-12-23-round12-items-a) | data/item_data/kinds.rs | matches |
| `item/type/EtcItemType.java` | 110 | audited, round 12 (parity-audit-2026-12-23-round12-items-a) | data/item_data/kinds.rs | matches |
| `item/type/ItemType.java` | 26 | n/a | game_loop/items/appearance.rs | data holder / enum |
| `item/type/MaterialType.java` | 53 | n/a |  | data holder / enum |
| `item/type/WeaponType.java` | 91 | audited, round 12 (parity-audit-2026-12-23-round12-items-a) | data/item_data/kinds.rs | left: `ETC` folds into `None` (attack type falls back to FIST) |

### `itemcontainer`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `itemcontainer/ClanWarehouse.java` | 125 | audited, round 12 (parity-audit-2026-12-23-round12-items-a) | game_loop/commerce/warehouse.rs | parity-audit-2026-12-22 §B Warehouse (refusals, view privilege); round 12: capacity, script events |
| `itemcontainer/Inventory.java` | 2320 | audited, round 12 (parity-audit-2026-12-23-round12-items-a) | model/inventory.rs, model/inventory/paperdoll.rs, game_loop/items/equip.rs, game_loop/items/item_skills.rs, game_loop/items/armor_sets.rs | fixed: bracelet/brooch listeners, bow/crossbow ammunition listener, equipItem hero and store gates; left: reloadEquippedItems |
| `itemcontainer/InventoryBlockType.java` | 39 | n/a | model/inventory.rs | plain enum |
| `itemcontainer/ItemContainer.java` | 728 | audited, round 12 (parity-audit-2026-12-23-round12-items-a) | model/inventory.rs, model/inventory/contents.rs, game_loop/character/inventory.rs | matches |
| `itemcontainer/Mail.java` | 166 | audited | game_loop/mail/ | parity-audit-2026-12-22 §B Mail |
| `itemcontainer/PetInventory.java` | 142 | audited, round 12 (parity-audit-2026-12-23-round12-items-a) | game_loop/servitor/pet.rs, game_loop/servitor/feeding.rs | fixed: a herb needs no slot on a pet's pickup |
| `itemcontainer/PlayerFreight.java` | 79 | audited | game_loop/commerce/warehouse.rs | parity-audit-2026-12-22 §B Warehouse (freight cap, merge) |
| `itemcontainer/PlayerInventory.java` | 1261 | audited, round 12 (parity-audit-2026-12-23-round12-items-a) | model/inventory.rs, model/inventory/contents.rs, game_loop/stats/weight.rs | fixed: destroyItemByItemId spares the worn copy, validateCapacity's quest and zero-slot branches |
| `itemcontainer/PlayerRefund.java` | 107 | audited | model/inventory.rs | parity-audit-2026-12-22 §B NPC shops (refund stacks) |
| `itemcontainer/PlayerWarehouse.java` | 58 | audited | game_loop/commerce/warehouse.rs | parity-audit-2026-12-22 §B Warehouse |
| `itemcontainer/Warehouse.java` | 28 | n/a |  | abstract base, no logic |

### `krateisCube`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `krateisCube/KrateiArena.java` | 882 | audited, round 17 | game_loop/events/krateis_cube.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §3 |
| `krateisCube/KrateiCubePlayer.java` | 74 | audited, round 17 | model/event.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §3 |
| `krateisCube/KrateiMsgType.java` | 31 | n/a |  | plain enum |
| `krateisCube/KrateisReward.java` | 53 | n/a | game_loop/events/arena.rs | data holder |

### `olympiad`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `olympiad/AbstractOlympiadGame.java` | 555 | audited | game_loop/olympiad/matches.rs | parity-audit-2026-12-23-round3 Olympiad and heroes; registration in parity-audit-2026-12-22 |
| `olympiad/CompetitionType.java` | 40 | audited | game_loop/olympiad/registration.rs | parity-audit-2026-12-23-round3 Olympiad and heroes; registration in parity-audit-2026-12-22 |
| `olympiad/Hero.java` | 957 | audited | game_loop/olympiad/heroes.rs | parity-audit-2026-12-23-round3 Olympiad and heroes; registration in parity-audit-2026-12-22 |
| `olympiad/Olympiad.java` | 1271 | audited | game_loop/olympiad.rs | parity-audit-2026-12-23-round3 Olympiad and heroes; registration in parity-audit-2026-12-22 |
| `olympiad/OlympiadAnnouncer.java` | 80 | audited | scheduler.rs | parity-audit-2026-12-23-round3 Olympiad and heroes; registration in parity-audit-2026-12-22 |
| `olympiad/OlympiadGameClassed.java` | 77 | audited | game_loop/olympiad/matches.rs | parity-audit-2026-12-23-round3 Olympiad and heroes; registration in parity-audit-2026-12-22 |
| `olympiad/OlympiadGameManager.java` | 255 | audited | game_loop/olympiad/matches.rs | parity-audit-2026-12-23-round3 Olympiad and heroes; registration in parity-audit-2026-12-22 |
| `olympiad/OlympiadGameNonClassed.java` | 55 | audited | game_loop/olympiad/matches.rs | parity-audit-2026-12-23-round3 Compared (OlympiadGameManager) |
| `olympiad/OlympiadGameNormal.java` | 869 | audited | game_loop/olympiad/matches.rs | parity-audit-2026-12-23-round3 Olympiad and heroes; registration in parity-audit-2026-12-22 |
| `olympiad/OlympiadGameState.java` | 36 | audited | model/olympiad.rs | parity-audit-2026-12-23-round3 Olympiad and heroes; registration in parity-audit-2026-12-22 |
| `olympiad/OlympiadGameTask.java` | 554 | audited | game_loop/olympiad/matches.rs | parity-audit-2026-12-23-round3 Olympiad and heroes; registration in parity-audit-2026-12-22 |
| `olympiad/OlympiadInfo.java` | 98 | audited | network/ (ExOlympiadMatchResult) | parity-audit-2026-12-23-round3 Compared (match result packet) |
| `olympiad/OlympiadManager.java` | 399 | audited | model/olympiad.rs, game_loop/olympiad/registration.rs | parity-audit-2026-12-22 §C Olympiad registration; parity-audit-2026-12-23-round3 |
| `olympiad/OlympiadStadium.java` | 196 | audited | game_loop/olympiad/stadium.rs | parity-audit-2026-12-23-round3 Olympiad and heroes; registration in parity-audit-2026-12-22 |
| `olympiad/Participant.java` | 189 | audited | model/olympiad.rs | parity-audit-2026-12-23-round3 Olympiad and heroes; registration in parity-audit-2026-12-22 |

### `options`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `options/EnchantOptions.java` | 50 | n/a |  | data holder / enum |
| `options/OptionDataCategory.java` | 63 | audited | data/variation_data.rs | parity-audit-2026-12-22-round2 §2 Augmentation Compared (fee lookup, category roll) |
| `options/OptionDataGroup.java` | 56 | audited | data/variation_data.rs | parity-audit-2026-12-22-round2 §2 Augmentation Compared (fee lookup, category roll) |
| `options/OptionSkillHolder.java` | 60 | n/a | data/option_data.rs | data holder / enum |
| `options/OptionSkillType.java` | 27 | n/a | game_loop/skills/effects/triggers.rs | data holder / enum |
| `options/Options.java` | 287 | audited, round 17 | game_loop/stats/options.rs | parity-audit-2026-12-24-round17-economy-leftovers §1 (traits, same-id, SkillCoolTime F) |
| `options/Variation.java` | 60 | audited | data/variation_data.rs | parity-audit-2026-12-22-round2 §2 Augmentation Compared (fee lookup, category roll) |
| `options/VariationFee.java` | 49 | audited | data/variation_data.rs | parity-audit-2026-12-22-round2 §2 Augmentation Compared (fee lookup, category roll) |
| `options/VariationInstance.java` | 81 | audited, round 17 | game_loop/stats/options.rs | parity-audit-2026-12-24-round17-economy-leftovers §1.6 |
| `options/VariationWeaponType.java` | 26 | n/a | data/variation_data.rs | data holder / enum |

### `petition`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `petition/Petition.java` | 176 | audited, round 17 | model/petition.rs, game_loop/moderation/petition.rs | parity-audit-2026-12-24-round17-player-holders §9.1 (id from the object pool); earlier: the petition chat gate (parity-audit-2026-12-22-round2 chat 11) |
| `petition/PetitionState.java` | 34 | n/a | game_loop/moderation/petition.rs | data holder / enum |
| `petition/PetitionType.java` | 34 | n/a | model/petition.rs | data holder / enum |

### `primeshop`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `primeshop/PrimeShopGroup.java` | 203 | n/a |  | prime shop: config-disabled (SCOPE.md) |
| `primeshop/PrimeShopItem.java` | 45 | n/a |  | prime shop: config-disabled (SCOPE.md) |

### `punishment`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `punishment/PunishmentAffect.java` | 41 | n/a | model/punishment.rs | data holder / enum |
| `punishment/PunishmentTask.java` | 265 | audited, round 17 | game_loop/moderation/punishment.rs | parity-audit-2026-12-24-round17-player-holders §9.2 (NO_CHAT visual; J fixed for non-character bans). Left: ended rows deleted, an already-expired start applied |
| `punishment/PunishmentType.java` | 41 | n/a | model/punishment.rs | data holder / enum |

### `residences`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `residences/AbstractResidence.java` | 368 | audited, round 16 | game_loop/clans/hall_function.rs | parity-audit-2026-12-24-round16-clans §9. Earlier: parity-audit-2026-12-22-round2 clan halls (functions, addFunction J 24) |
| `residences/Bidder.java` | 70 | audited | game_loop/clans/hall_auction.rs | parity-audit-2026-12-22-round2 §3 Auction |
| `residences/ClanHall.java` | 412 | audited, round 16 | game_loop/clans/hall_auction.rs | parity-audit-2026-12-24-round16-clans §9 (lease check, banish, doors). Earlier: parity-audit-2026-12-22-round2 §3 Ownership and rent |
| `residences/ClanHallAuction.java` | 187 | audited | game_loop/clans/hall_auction.rs | parity-audit-2026-12-22-round2 §3 Auction |
| `residences/ClanHallTeleportHolder.java` | 53 | n/a | data/residence_function_data.rs | data holder / enum |
| `residences/ResidenceFunction.java` | 193 | audited, round 16 | game_loop/clans/hall_function.rs | parity-audit-2026-12-24-round16-clans §9. Earlier: parity-audit-2026-12-22-round2 §3 Manager (renewal, expiry) |
| `residences/ResidenceFunctionTemplate.java` | 101 | n/a | data/residence_function_data.rs | data holder / enum |
| `residences/ResidenceFunctionType.java` | 37 | n/a | scripts/ai/others/clan_hall_manager.rs | data holder / enum |
| `residences/ResidenceType.java` | 27 | n/a | game_loop/skills/conditions.rs | data holder / enum |

### `script`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `script/Event.java` | 36 | n/a |  | base class / holder / constants |
| `script/Faction.java` | 70 | audited | game_loop/character/faction.rs | parity-audit-2026-12-24-round15-quest-runtime-instances §3 |
| `script/InstanceScript.java` | 305 | audited | game_loop/space/instances.rs, game_loop/quests/ctx_instance.rs | parity-audit-2026-12-24-round15-quest-runtime-instances §8 |
| `script/LongTimeEvent.java` | 614 | audited | game_loop/events/long_time_event.rs | parity-audit-2026-12-24-round15-quest-runtime-instances §5. Left: dates are UTC; a broken config still loads its dates |
| `script/NpcLogListHolder.java` | 58 | n/a |  | base class / holder / constants |
| `script/Quest.java` | 6384 | audited | game_loop/quests/ | parity-audit-2026-12-24-round15-quest-api (items, rewards and rates, party helpers, timers, spawns, drops, UI helpers); earlier: startQuest log list, showQuestWindow refusals (parity-audit-2026-12-22 §D/F). Left: no radar marker list; timers keyed (quest, name) per player; `getRandomPartyMember(player)`/`(player, npc)` unshared |
| `script/QuestCondition.java` | 68 | n/a |  | base class / holder / constants |
| `script/QuestSound.java` | 182 | audited | network/server_packets/quest.rs | parity-audit-2026-12-24-round15-quest-runtime-instances §3 |
| `script/QuestState.java` | 872 | audited | game_loop/quests/ctx.rs, model/quest.rs | setCond completed-step flags (parity-audit-2026-12-23-round5-quests-b §10364/10365); parity-audit-2026-12-24-round15-quest-runtime-instances §1 |
| `script/QuestTimer.java` | 164 | audited | game_loop/quests/ctx_npc.rs, game_loop/quests/dispatch.rs | parity-audit-2026-12-24-round15-quest-runtime-instances §2. Left: NPC decay does not cancel a QuestTimer; no player-less or repeating QuestTimer |
| `script/QuestType.java` | 27 | n/a |  | base class / holder / constants |
| `script/Script.java` | 32 | n/a |  | base class / holder / constants |
| `script/State.java` | 84 | n/a |  | base class / holder / constants |

### `script/timers`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `script/timers/IEventTimerCancel.java` | 31 | n/a |  | interface |
| `script/timers/IEventTimerEvent.java` | 31 | n/a |  | interface |
| `script/timers/TimerExecutor.java` | 286 | audited | game_loop/quests/timers.rs | parity-audit-2026-12-24-round15-quest-runtime-instances §2 |
| `script/timers/TimerHolder.java` | 195 | audited | game_loop/quests/timers.rs | parity-audit-2026-12-24-round15-quest-runtime-instances §2 |

### `shuttle`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `shuttle/ShuttleDataHolder.java` | 82 | n/a | data/shuttle_data.rs | data holder |
| `shuttle/ShuttleEngine.java` | 124 | audited, round 17 | game_loop/space/shuttles.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §2 |
| `shuttle/ShuttleStop.java` | 85 | audited, round 17 | data/shuttle_data.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §2 |

### `siege`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `siege/Castle.java` | 1296 | audited, round 16 | game_loop/siege/ | parity-audit-2026-12-23-round3 §3; parity-audit-2026-12-24-round16-castles-forts §1–2 (side skills, taxes/treasury, functions persisted, door upgrades). Left: removeOwner via Clan, door max HP in packets (Door batch) |
| `siege/CastleSide.java` | 27 | n/a | game_loop/siege/treasury.rs | data holder / enum / interface |
| `siege/CastleSpawnHolder.java` | 45 | n/a | data/castle_siege_guards.rs | data holder / enum / interface |
| `siege/CombatFlag.java` | 126 | audited | model/fort.rs | parity-audit-2026-12-23-round3 Compared (pickup/drop) |
| `siege/Fort.java` | 1296 | audited, round 16 | model/fort.rs, game_loop/fort/ | parity-audit-2026-12-23-round3; parity-audit-2026-12-24-round16-castles-forts §6 |
| `siege/FortSiege.java` | 1352 | audited, round 16 | game_loop/fort.rs | parity-audit-2026-12-23-round3; parity-audit-2026-12-24-round16-castles-forts §5 (commanders, barracks, guards) |
| `siege/FortSpawnHolder.java` | 57 | n/a |  | data holder / enum / interface |
| `siege/FortTeleportWhoType.java` | 28 | n/a |  | data holder / enum / interface |
| `siege/FortUpdater.java` | 108 | audited, round 16 | game_loop/fort/owner.rs | parity-audit-2026-12-24-round16-castles-forts §6 |
| `siege/FortUpdaterType.java` | 27 | n/a | game_loop/fort/owner.rs | data holder / enum / interface |
| `siege/Siegable.java` | 66 | n/a |  | data holder / enum / interface |
| `siege/Siege.java` | 1808 | audited | game_loop/siege/ | parity-audit-2026-12-23-round3 §1–5 and Compared (lifecycle, schedule, registration, engraving, guards, HQ) |
| `siege/SiegeClan.java` | 89 | audited, round 16 | model/siege.rs | parity-audit-2026-12-24-round16-castles-forts §8 |
| `siege/SiegeClanType.java` | 28 | n/a | model/siege.rs | data holder / enum / interface |
| `siege/SiegeGuardHolder.java` | 70 | n/a | data/castle_siege_guards.rs | data holder / enum / interface |
| `siege/SiegeGuardType.java` | 30 | n/a |  | data holder / enum / interface |
| `siege/SiegeScheduleDate.java` | 60 | n/a | game_loop/siege/schedule.rs | data holder / enum / interface |
| `siege/SiegeTeleportWhoType.java` | 29 | n/a |  | data holder / enum / interface |
| `siege/TaxType.java` | 26 | n/a | game_loop/siege/treasury.rs | data holder / enum / interface |
| `siege/TowerSpawn.java` | 74 | audited, round 16 | data/siege_data.rs | parity-audit-2026-12-24-round16-castles-forts §3.3 |

### `siege/manor`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `siege/manor/CropProcure.java` | 36 | audited | model/manor.rs | parity-audit-2026-12-23-round4-manor (whole audit) |
| `siege/manor/ManorMode.java` | 28 | audited | game_loop/manor.rs | parity-audit-2026-12-23-round4-manor (whole audit) |
| `siege/manor/Seed.java` | 143 | audited | data/manor_data.rs | parity-audit-2026-12-23-round4-manor (whole audit) |
| `siege/manor/SeedProduction.java` | 80 | audited | model/manor.rs | parity-audit-2026-12-23-round4-manor (whole audit) |

### `skill`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `skill/AbnormalType.java` | 622 | audited | model/skill/abnormal.rs | abnormal list; parity-audit-2026-12-23-round13-skill-objects §5 (ids identical) |
| `skill/AbnormalVisualEffect.java` | 297 | audited | model/skill/abnormal.rs | parity-audit-2026-12-23-round13-skill-objects §5 (ids identical) |
| `skill/BuffFinishTask.java` | 99 | audited | game_loop/skills/effects/ticks.rs, game_loop/tasks.rs | audited, round 9 (parity-audit-2026-12-23-round9-skill-runtime §4) |
| `skill/BuffInfo.java` | 478 | audited | model/skill/active_buff.rs, game_loop/skills/effects/ticks.rs | audited, round 9 (parity-audit-2026-12-23-round9-skill-runtime §4); left: un-parking a buff restored at login says "felt" (4.4) |
| `skill/CommonSkill.java` | 95 | n/a | game_loop/skills/expertise.rs | id list / enum / interface |
| `skill/EffectScope.java` | 59 | n/a | data/skill_data/build.rs | id list / enum / interface |
| `skill/ISkillCondition.java` | 28 | n/a | model/skill/condition.rs | id list / enum / interface |
| `skill/MountEnabledSkillList.java` | 35 | n/a | game_loop/skills/conditions.rs | id list / enum / interface |
| `skill/Skill.java` | 1917 | partial | model/skill.rs, data/skill_data/ | audited, round 9 (parity-audit-2026-12-23-round9-skill-runtime §2, §3.1): applyEffects, activateSkill, getBuffType. Left: the reflection instant/continuous split (2.4). Not reached: checkCondition, getTargetsAffected, the PvP flag for buffing a flagged summon |
| `skill/SkillBuffType.java` | 61 | n/a | model/skill.rs | id list / enum / interface |
| `skill/SkillCaster.java` | 1309 | audited | game_loop/skills/cast/ | audited, round 9 (parity-audit-2026-12-23-round9-skill-runtime §1); shots per cast fixed in round 1 |
| `skill/SkillCastingType.java` | 42 | n/a | network/server_packets/skill.rs | id list / enum / interface |
| `skill/SkillChannelized.java` | 77 | audited | game_loop/skills/cast/channeling.rs | audited, round 9 (parity-audit-2026-12-23-round9-skill-runtime §5) |
| `skill/SkillChannelizer.java` | 243 | audited | game_loop/skills/cast/channeling.rs | audited, round 9 (parity-audit-2026-12-23-round9-skill-runtime §5) |
| `skill/SkillConditionScope.java` | 55 | n/a | model/skill.rs | id list / enum / interface |
| `skill/SkillOperateType.java` | 283 | audited | data/skill_data/build.rs | parity-audit-2026-12-23-round13-skill-objects §5 |
| `skill/TriggerCastInfo.java` | 71 | audited | game_loop/skills/cast/trigger.rs | audited, round 9 (parity-audit-2026-12-23-round9-skill-runtime Compared) |

### `skill/enums`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `skill/enums/AcquireSkillType.java` | 65 | n/a | game_loop/skills/acquire.rs | plain enum |
| `skill/enums/BasicProperty.java` | 38 | n/a | game_loop/stats/basic_property.rs | plain enum |
| `skill/enums/DamageByAttackType.java` | 30 | n/a |  | plain enum |
| `skill/enums/DispelSlotType.java` | 27 | n/a | model/skill/effects.rs | plain enum |
| `skill/enums/FlyType.java` | 35 | n/a | data/skill_data/build/control.rs | plain enum |
| `skill/enums/NextActionType.java` | 27 | n/a | model/skill.rs | plain enum |
| `skill/enums/ReduceDropType.java` | 28 | n/a | model/skill.rs | plain enum |
| `skill/enums/SkillConditionAffectType.java` | 27 | n/a | model/skill.rs | plain enum |
| `skill/enums/SkillConditionAlignment.java` | 44 | n/a |  | plain enum |
| `skill/enums/SkillConditionCompanionType.java` | 26 | n/a | model/skill/condition.rs | plain enum |
| `skill/enums/SkillConditionPercentType.java` | 42 | n/a | model/skill.rs | plain enum |
| `skill/enums/SkillEnchantType.java` | 29 | n/a | game_loop/skills/enchant.rs | plain enum |
| `skill/enums/SkillFinishType.java` | 31 | n/a | game_loop/skills/effects/triggers.rs | plain enum |
| `skill/enums/StatModifierType.java` | 26 | n/a | data/skill_data/build/stats.rs | plain enum |
| `skill/enums/StorageType.java` | 31 | n/a |  | plain enum |

### `skill/holders`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `skill/holders/AttachSkillHolder.java` | 50 | n/a |  | data holder |
| `skill/holders/SkillHolder.java` | 115 | n/a | scripts/quests/q00421_little_wings_big_adventure.rs | data holder |
| `skill/holders/SkillLearn.java` | 282 | audited | data/skill_tree.rs | learn checks compared in parity-audit-2026-12-22-round2 §1 through the handlers; parity-audit-2026-12-23-round13-skill-objects §5 (column) |
| `skill/holders/SkillUseHolder.java` | 53 | n/a | model/components/combat.rs | data holder |
| `skill/holders/TemplateChanceHolder.java` | 51 | n/a |  | data holder |

### `skill/targets`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `skill/targets/AffectObject.java` | 37 | n/a | game_loop/skills/affect.rs, game_loop/skills/cast/target.rs | enum; behaviour is in the target/affect handlers (scripts part) |
| `skill/targets/AffectScope.java` | 67 | n/a | game_loop/skills/affect.rs, game_loop/skills/cast/target.rs | enum; behaviour is in the target/affect handlers (scripts part) |
| `skill/targets/TargetType.java` | 67 | n/a | game_loop/skills/affect.rs, game_loop/skills/cast/target.rs | enum; behaviour is in the target/affect handlers (scripts part) |

### `spawns`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `spawns/NpcSpawnTemplate.java` | 682 | audited, round 13 | data/spawn_data.rs | parity-audit-2026-12-23-round13-npc-world §4 |
| `spawns/Spawn.java` | 637 | audited, round 13 | game_loop/npc/spawn.rs | parity-audit-2026-12-23-round13-npc-world §4. Earlier: respawn used by the fixed garrison (parity-audit-2026-12-23-round3 §4.2) |
| `spawns/SpawnGroup.java` | 177 | audited, round 13 | data/spawn_data.rs | parity-audit-2026-12-23-round13-npc-world §4 |
| `spawns/SpawnTemplate.java` | 246 | audited, round 13 | data/spawn_data.rs | parity-audit-2026-12-23-round13-npc-world §4 |

### `stats`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `stats/BaseStat.java` | 149 | audited, round 8 | model/stats.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/BasicPropertyResist.java` | 76 | audited, round 8 | game_loop/stats/basic_property.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/Formulas.java` | 1671 | audited, round 8 | model/formulas/ | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/IStatFunction.java` | 339 | audited, round 8 | model/enchant_bonus.rs, model/player_stats.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/MoveType.java` | 28 | n/a |  | plain enum |
| `stats/Stat.java` | 417 | audited, round 8 | data/skill_data/registry.rs, model/stats.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/TraitType.java` | 131 | audited, round 8 | model/skill/traits.rs | parity-audit-2026-12-23-round8-stats-formulas |

### `stats/finalizers`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `stats/finalizers/AttributeFinalizer.java` | 94 | audited, round 8 | model/attributes.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/finalizers/BaseStatFinalizer.java` | 54 | audited, round 8 | model/components/stats.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/finalizers/MAccuracyFinalizer.java` | 56 | audited, round 8 | model/player_stats.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/finalizers/MAttackFinalizer.java` | 74 | audited, round 8 | model/player_stats.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/finalizers/MAttackSpeedFinalizer.java` | 56 | audited, round 8 | game_loop/npc.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/finalizers/MCritRateFinalizer.java` | 70 | audited, round 8 | model/player_stats.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/finalizers/MDefenseFinalizer.java` | 107 | audited, round 8 | model/player_stats.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/finalizers/MEvasionRateFinalizer.java` | 71 | audited, round 8 | model/player_stats.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/finalizers/MaxCpFinalizer.java` | 49 | audited, round 8 | model/max_vitals.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/finalizers/MaxHpFinalizer.java` | 133 | audited, round 8 | model/max_vitals.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/finalizers/MaxMpFinalizer.java` | 80 | audited, round 8 | model/max_vitals.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/finalizers/MpVampiricChanceFinalizer.java` | 43 | audited, round 8 | game_loop/combat/damage.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/finalizers/PAccuracyFinalizer.java` | 90 | audited, round 8 | game_loop/npc.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/finalizers/PAttackFinalizer.java` | 73 | audited, round 8 | model/player_stats.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/finalizers/PAttackSpeedFinalizer.java` | 55 | audited, round 8 | model/formulas/timing.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/finalizers/PCriticalRateFinalizer.java` | 70 | audited, round 8 | model/enchant_bonus.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/finalizers/PDefenseFinalizer.java` | 110 | audited, round 8 | model/player_stats.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/finalizers/PEvasionRateFinalizer.java` | 100 | audited, round 8 | game_loop/npc.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/finalizers/PRangeFinalizer.java` | 37 | audited, round 8 | model/player_stats.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/finalizers/PSkillCritRateFinalizer.java` | 63 | audited, round 8 | model/stats.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/finalizers/RandomDamageFinalizer.java` | 37 | audited, round 8 | model/player_stats.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/finalizers/RegenCPFinalizer.java` | 59 | audited, round 8 | game_loop/stats/regen.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/finalizers/RegenHPFinalizer.java` | 211 | audited, round 8 | game_loop/stats/regen.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/finalizers/RegenMPFinalizer.java` | 151 | audited, round 8 | game_loop/stats/regen.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/finalizers/ShieldDefenceFinalizer.java` | 37 | audited, round 8 | model/stats.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/finalizers/ShieldDefenceRateFinalizer.java` | 37 | audited, round 8 | model/stats.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/finalizers/ShotsBonusFinalizer.java` | 75 | audited, round 8 | model/player_stats.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/finalizers/SpeedFinalizer.java` | 128 | audited, round 8 | model/player_stats.rs | parity-audit-2026-12-23-round8-stats-formulas |
| `stats/finalizers/VampiricChanceFinalizer.java` | 39 | audited, round 8 | model/stats.rs | parity-audit-2026-12-23-round8-stats-formulas |

### `stats/functions`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `stats/functions/AbstractFunction.java` | 130 | audited, round 12 | data/item_data/template.rs | item `<stats>` (DocumentItem builds only `add`); parity-audit-2026-12-23-round12-items-b §5 |
| `stats/functions/FuncAdd.java` | 45 | audited, round 12 | data/item_data/template.rs | item `<stats>` (DocumentItem builds only `add`); parity-audit-2026-12-23-round12-items-b §5 |
| 4 files: FuncDiv, FuncMul, FuncSet, FuncSub | 187 | n/a |  | DocumentItem builds only `add`; no item uses this operation |
| `stats/functions/FuncTemplate.java` | 110 | audited, round 12 | data/item_data/template.rs | item `<stats>` (DocumentItem builds only `add`); parity-audit-2026-12-23-round12-items-b §5 |
| `stats/functions/StatFunction.java` | 50 | audited, round 12 | data/item_data/template.rs | item `<stats>` (DocumentItem builds only `add`); parity-audit-2026-12-23-round12-items-b §5 |

### `teleporter`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `teleporter/TeleportHolder.java` | 381 | audited, round 17 | data/teleporter_data.rs, game_loop/npc/teleporter.rs | parity-audit-2026-12-24-round17-economy-leftovers §7 (nearest-castle busy check F). Left: half-price window in UTC; clan-hall doTeleport in parity-audit-2026-12-22-round2 |
| `teleporter/TeleportLocation.java` | 104 | n/a | data/teleporter_data.rs | data holder |

### `undergroundColiseum`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `undergroundColiseum/UCArena.java` | 518 | audited, round 17 | model/event.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §4 |
| `undergroundColiseum/UCBestTeam.java` | 60 | n/a |  | data holder |
| `undergroundColiseum/UCPoint.java` | 109 | audited, round 17 | game_loop/events/underground_coliseum.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §4 |
| `undergroundColiseum/UCReward.java` | 50 | n/a | game_loop/events/arena.rs | data holder |
| `undergroundColiseum/UCRunningTask.java` | 110 | audited, round 17 | game_loop/events/underground_coliseum.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §4 |
| `undergroundColiseum/UCTeam.java` | 459 | audited, round 17 | game_loop/events/underground_coliseum.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §4 |
| `undergroundColiseum/UCWaiting.java` | 78 | audited, round 17 | model/event.rs | parity-audit-2026-12-24-round17-vehicles-doors-misc §4 |

### `variables`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `variables/AbstractVariables.java` | 233 | audited | model/components/player.rs | parity-audit-2026-12-24-round15-quest-runtime-instances §9 |
| `variables/AccountVariables.java` | 255 | audited | game_loop/helpers/lookup.rs | parity-audit-2026-12-24-round15-quest-runtime-instances §9 |
| `variables/ClanVariables.java` | 254 | audited | model/clan.rs | parity-audit-2026-12-24-round15-quest-runtime-instances §9 |
| `variables/ItemVariables.java` | 280 | audited | db.rs | parity-audit-2026-12-24-round15-quest-runtime-instances §9 |
| `variables/NpcVariables.java` | 74 | n/a |  | in-memory key-value map |
| `variables/PlayerVariables.java` | 291 | audited | model/components/player.rs, game_loop/helpers/lookup.rs | parity-audit-2026-12-24-round15-quest-runtime-instances §9 |

### `zone`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `zone/AbstractZoneSettings.java` | 29 | n/a |  | base class |
| `zone/ZoneForm.java` | 62 | audited | data/spawn_data.rs | parity-audit-2026-12-24-round14-zones-world §7 |
| `zone/ZoneId.java` | 58 | n/a | data/zone_data.rs | plain enum |
| `zone/ZoneRegion.java` | 141 | audited | game_loop/space/zones.rs | parity-audit-2026-12-24-round14-zones-world §6 |
| `zone/ZoneRespawn.java` | 174 | audited | data/zone_data.rs | parity-audit-2026-12-24-round14-zones-world §6 |
| `zone/ZoneType.java` | 671 | audited | data/zone_data.rs, game_loop/space/zones.rs | parity-audit-2026-12-24-round14-zones-world §1. Left: dynamic zone ids |

### `zone/form`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `zone/form/ZoneCuboid.java` | 151 | audited | data/spawn_data.rs | parity-audit-2026-12-24-round14-zones-world §7.1 |
| `zone/form/ZoneCylinder.java` | 173 | audited | data/spawn_data.rs | parity-audit-2026-12-24-round14-zones-world §7 |
| `zone/form/ZoneNPoly.java` | 187 | audited | data/spawn_data.rs | parity-audit-2026-12-24-round14-zones-world §7. Left: Polygon edge rules |

### `zone/type`

| Java path | lines | status | port location | audit ref / note |
|---|---:|---|---|---|
| `zone/type/ArenaZone.java` | 55 | audited | data/zone_data.rs, game_loop/space/zones.rs | parity-audit-2026-12-24-round14-zones-world §3.1 |
| `zone/type/BalthusKnightZone.java` | 60 | audited | data/zone_data.rs, game_loop/space/zones.rs | parity-audit-2026-12-24-round14-zones-world §4.4 |
| `zone/type/BannedSpawnTerritory.java` | 56 | audited | data/spawn_data.rs, game_loop/space/zones.rs | parity-audit-2026-12-24-round14-zones-world §4.4 |
| `zone/type/CastleZone.java` | 57 | audited | data/zone_data.rs, game_loop/space/zones.rs | parity-audit-2026-12-24-round14-zones-world §5.3 |
| `zone/type/ClanHallZone.java` | 78 | audited | data/zone_data.rs | parity-audit-2026-12-24-round14-zones-world §5.10 |
| 4 files: ConditionZone, DamageZone, DerbyTrackZone, EffectZone | 659 | audited | data/zone_data.rs, game_loop/space/effect_zones.rs | parity-audit-2026-12-24-round14-zones-world §2. Left: EffectZone skill conditions, unitTick, maxDynamicSkillCount |
| `zone/type/FishingZone.java` | 104 | audited | game_loop/activities/fishing.rs | parity-audit-2026-12-23-round4-fishing §6 |
| `zone/type/FortZone.java` | 57 | audited | data/zone_data.rs, game_loop/space/zones.rs | parity-audit-2026-12-24-round14-zones-world §5.4 |
| `zone/type/HqZone.java` | 76 | audited | data/zone_data.rs, game_loop/space/zones.rs | parity-audit-2026-12-24-round14-zones-world §5.6 |
| `zone/type/JailZone.java` | 101 | audited | game_loop/moderation/punishment.rs, game_loop/space/zones.rs | parity-audit-2026-12-24-round14-zones-world §3.4–3.6. Left: 2 s return delay |
| `zone/type/LandingZone.java` | 51 | audited | data/zone_data.rs, game_loop/space/zones.rs | parity-audit-2026-12-24-round14-zones-world §4.4 |
| `zone/type/MotherTreeZone.java` | 109 | audited | data/zone_data.rs, game_loop/space/zones.rs | parity-audit-2026-12-24-round14-zones-world §3.2–3.3 |
| `zone/type/NoLandingZone.java` | 89 | audited | game_loop/space/zones.rs, game_loop/admin/mounts.rs (`on_no_landing_change`) | parity-audit-2026-12-24-round14-zones-world §5.9; parity-audit-2026-12-24-round17-vehicles-doors-misc §7 (re-checked) |
| `zone/type/NoPvPZone.java` | 119 | n/a |  | no zone of this type on the dist |
| `zone/type/NoRestartZone.java` | 113 | audited | data/zone_data.rs, game_loop/space/zones.rs | parity-audit-2026-12-24-round14-zones-world §4.1 |
| `zone/type/NoStoreZone.java` | 51 | audited | data/zone_data.rs, game_loop/space/zones.rs | parity-audit-2026-12-24-round14-zones-world §3.9 |
| `zone/type/NoSummonFriendZone.java` | 45 | audited | data/zone_data.rs, game_loop/space/zones.rs | parity-audit-2026-12-24-round14-zones-world §5.7 |
| `zone/type/OlympiadStadiumZone.java` | 190 | audited | game_loop/olympiad/stadium.rs | parity-audit-2026-12-23-round3 Olympiad Compared and §3.2 |
| `zone/type/PeaceZone.java` | 113 | audited | data/zone_data.rs, game_loop/space/zones.rs | parity-audit-2026-12-24-round14-zones-world §3.7. Left: PeaceZoneMode 1 NO_STORE skip |
| `zone/type/ResidenceHallTeleportZone.java` | 90 | n/a |  | no zone of this type on the dist |
| `zone/type/ResidenceTeleportZone.java` | 78 | audited | data/zone_data.rs, game_loop/space/zones.rs | parity-audit-2026-12-24-round14-zones-world §5.5, §5.7 |
| `zone/type/ResidenceZone.java` | 56 | audited | game_loop/clans/ | parity-audit-2026-12-22-round2 clan halls 22 (banishForeigners); parity-audit-2026-12-24-round14-zones-world §5.3–5.4 |
| `zone/type/RespawnZone.java` | 64 | audited | data/map_region.rs, game_loop/space/zones.rs | parity-audit-2026-12-24-round14-zones-world §4.4 |
| `zone/type/SayuneZone.java` | 84 | audited | data/zone_data.rs, game_loop/space/zones.rs | parity-audit-2026-12-24-round14-zones-world §4.4 |
| `zone/type/ScriptZone.java` | 45 | audited | data/zone_data.rs, game_loop/space/zones.rs | parity-audit-2026-12-24-round14-zones-world §4.4 |
| `zone/type/SiegableHallZone.java` | 70 | n/a |  | no zone of this type on the dist |
| `zone/type/SiegeZone.java` | 412 | audited | data/zone_data.rs, game_loop/space/zones.rs | parity-audit-2026-12-24-round14-zones-world §5 |
| `zone/type/SpawnTerritory.java` | 66 | audited | data/spawn_data.rs, game_loop/space/zones.rs | parity-audit-2026-12-24-round14-zones-world §7.1 |
| `zone/type/SwampZone.java` | 145 | audited | data/zone_data.rs, game_loop/space/zones.rs | parity-audit-2026-12-24-round14-zones-world §2.2–2.3. Left: eventId triggers, summon slowdown |
| `zone/type/TaxZone.java` | 86 | audited | data/zone_data.rs, game_loop/space/zones.rs | parity-audit-2026-12-24-round14-zones-world §4.4 |
| `zone/type/TeleportZone.java` | 74 | audited | data/zone_data.rs, game_loop/space/zones.rs | parity-audit-2026-12-24-round14-zones-world §4.2. Left: NPCs not teleported |
| `zone/type/UndyingZone.java` | 45 | n/a |  | no zone of this type on the dist |
| `zone/type/WaterZone.java` | 123 | audited | game_loop/space/water.rs, game_loop/activities/fishing.rs | parity-audit-2026-12-24-round14-zones-world §4.3. Left: NPC info refresh |

## Suggested next audits

Highest gameplay impact first. Each batch is one audit of the usual shape (both sides read,
V/M/J findings, "Compared" and "Not reached" lists). The last column is the strict line
coverage (partial counted as zero, n/a excluded; today 11.8 %) once that batch and every
batch before it are done. Reaching 90 % takes batches 1-19; 1-14 already give two thirds.
Where a file is partial, the batch covers what its note lists as not compared.

| # | Batch | Units | Java lines | Strict coverage after |
|---|---|---:|---:|---:|
| 1 | Stats and formulas | 36 | 6 313 | 16.5 % |
| 2 | `Creature` | 1 | 6 119 | 21.0 % |
| 3 | HP, damage and the NPC side | 14 | 5 736 | 25.3 % |
| 4 | Skill runtime | 13 | 6 121 | 29.8 % |
| 5 | `Player`, part 1, and `PlayerStat` | 2 | 4 762 | 33.4 % |
| 6 | `Player`, part 2 | (1) | 4 000 | 36.4 % |
| 7 | `Player`, part 3 | (1) | 4 000 | 39.3 % |
| 8 | `Player`, part 4 | (1) | 3 366 | 41.8 % |
| 9 | Items A: containers and equipping | 14 | 5 858 | 46.2 % |
| 10 | Items B: item, template, conditions | 40 | 6 513 | 51.0 % |
| 11 | The NPC world | 25 | 6 350 | 55.8 % |
| 12 | Skill objects: cubics, traps, transforms | 21 | 4 622 | 59.2 % |
| 13 | Summons and pets, the rest | 8 | 4 869 | 62.8 % |
| 14 | Zones and the world grid | 39 | 6 905 | 68.0 % |
| 15 | `Quest` (the script API) | 1 | 6 384 | 72.7 % |
| 16 | Quest runtime, instances, variables | 18 | 6 665 | 77.7 % |
| 17 | Clans, command channels, clan halls | 13 | 6 685 | 82.7 % |
| 18 | Castles and fortresses, the rest | 16 | 6 644 | 87.6 % |
| 19 | Player holders and social | 23 | 5 423 | 91.6 % |
| 20 | Economy leftovers | 23 | 4 470 | 95.0 % |
| 21 | Vehicles, minigames, misc | 35 | 6 779 | 100.0 % |

1. **Stats and formulas.** `stats/Formulas` (the arms PLAN S6 did not retranscribe: blow and
   lethal, reflect, counter, cancel/dispel chance, attack and cast time, shield block, fall
   damage, karma/PvP), all 29 `stats/finalizers/*`, `BaseStat`, `Stat`, `IStatFunction`,
   `TraitType`, `BasicPropertyResist`, `actor/stat/CreatureStat`. Every hit and every
   UserInfo number goes through these; S6 re-ported them, no audit has compared them.
2. **`actor/Creature`** (6 119 lines, one file; two sittings): auto-attack (`doAttack`,
   `onHitTimer`, hit/miss/crit/shield), cast entry and abort, `reduceCurrentHp`, `doDie`,
   movement and `teleToLocation`, `isAutoAttackable`, `removeSkill` aside (done).
3. **HP, damage and the NPC side.** All 11 `actor/status/*` (`PlayerStatus.reduceHp`'s CP/
   transfer/duel/Olympiad branches, regen tasks), the rest of `Attackable` (hate list,
   over-hit, command-channel claim, champion, sweep/spoil state, returnHome), `Npc` (bypass,
   chat window, doDie with mp reward, castle/hall lookup, say), `Playable`.
4. **Skill runtime.** `skill/Skill` (checkCondition, getTargetsAffected, applyEffects,
   reuse, item consume), `skill/SkillCaster` (cast timing, consume, abort, `callSkill`,
   shots), `skill/BuffInfo`, `actor/holders/creature/EffectList` (stacking by abnormal
   type/level, limits, dispel order, packets), channelizer, `BuffFinishTask`,
   `TriggerCastInfo`, `effects/AbstractEffect`, `EffectTickTask`, `EffectFlag`,
   `EffectType`, `TimeStamp`.
5. **`Player`, lines 1-4000, and `actor/stat/PlayerStat`.** Fields and class/subclass
   accessors, quest-state storage, PvP flag, expertise penalties, weight, `addItem`/
   `destroyItem` family; PlayerStat's exp/sp gain, vitality, talisman/brooch/agathion sizes.
   Skip the methods already compared (sitDown/standUp, setPlayerClass, setActiveClass).
6. **`Player`, lines 4000-8000.** Item exchange and destruction, `broadcastUserInfo`,
   equipment getters, `updatePvPStatus` and karma, warehouses and trade, `mount`, the forums,
   store/restore. Skip the death/karma paths of round 1.
7. **`Player`, lines 8000-12000.** `addSkill`/`removeSkill` bookkeeping, `useMagic` and
   its gates, auto shots, observer mode, block checks, `sendSkillList`, water task,
   `onPlayerEnter`'s task setup, vehicles.
8. **`Player`, lines 12000-end.** Clan power grade, transform skills, charges and souls,
   silence mode, recommendations, block checker, faction, requests, fishing (compared in
   round 4), training camp, `deleteMe`/logout.
9. **Items A.** `itemcontainer/Inventory` (paperdoll listeners: armor sets, item skills,
   grade penalty, `equipItem` beyond S5), `PlayerInventory`, `ItemContainer`, `PetInventory`,
   `ClanWarehouse`, `item/Armor`, `Weapon`, `EtcItem`, `CrystalType`, `EtcItemType`,
   `WeaponType`, `BodyPart`, `BroochJewel`, `InventoryEnableTask`.
10. **Items B.** `item/instance/Item` (mana and time-limited items, enchant/attribute/augment
    state, update and DB rows, decay and pickup protection), `item/ItemTemplate` beyond
    checkCondition, the 34 ported `conditions/*` against `DocumentBase`/`DocumentItem`,
    `stats/functions` (`FuncAdd`, `FuncTemplate`, `AbstractFunction`, `StatFunction`).
11. **The NPC world.** `spawns/*` (4), `NpcTemplate` beyond drops, `CreatureTemplate`,
    `PlayerTemplate`, `AggroInfo`, `MinionList`, `WalkInfo`, `Monster`, `Guard`,
    `GrandBoss`, `RaidBoss` (rest), `FriendlyNpc`, `FriendlyMob`, terrain objects,
    `EventMonster`, `Chest`, `MpRewardTask`, `ArrivedTask`, `NotifyAITask`,
    `CommandChannelTimer`, `NpcStat`.
12. **Skill objects.** `AbnormalType` and `AbnormalVisualEffect` ids, `SkillOperateType`,
    `SkillLearn`, the cubic family (6), `Trap` and its 3 tasks, `EffectPoint`, `Decoy`,
    `Doppelganger`, `Transform`, `TransformTemplate`, `ResetChargesTask`, `ResetSoulsTask`.
13. **Summons and pets.** What round 2 did not reach in `Summon`, `Pet`, `Servitor`;
    `PetManager` (evolve, exchange), `TamedBeast`, `SummonStat`, `PlayableStat` (rest),
    `PetFeedTask`.
14. **Zones and the world grid.** `ZoneType` (enter/exit and character lists), `ZoneRegion`,
    `ZoneRespawn`, the 3 forms, the 29 zone types not yet audited (Peace, Damage, Effect,
    Swamp, Jail, NoRestart, MotherTree, Condition, Tax, Teleport, …, the rest of `WaterZone`
    and `SiegeZone`, and `NoLandingZone`, which is not ported: no wyvern dismount),
    `World`, `WorldObject`, `WorldRegion`.
15. **`script/Quest`** (6 384 lines): the API every script calls (giveItems/takeItems,
    rewards and rates, party/command-channel helpers, timers, spawn helpers, listeners),
    which round 5 trusted while comparing 60 quests.
16. **Quest runtime, instances, variables.** `QuestState`, `QuestTimer`, `TimerExecutor`,
    `TimerHolder`, `InstanceScript`, `LongTimeEvent`, `QuestSound`, `Faction`, the
    announcements (3), the rest of `Instance` and `InstanceTemplate`, the 5 variable stores.
17. **Clans.** `Clan` (reputation, skills, subpledges, crests, ranks, storeMe/restore),
    `ClanMember`, `ClanPrivileges`, `ClanWar` (state machine), `VillageMaster` (alliance,
    subpledges, rename), `CommandChannel`, `AbstractPlayerGroup`, the 3 matching rooms, the
    rest of `AbstractResidence`, `ClanHall`, `ResidenceFunction`.
18. **Castles and fortresses.** The rest of `Castle` (taxes, treasury, functions, door
    upgrades), `Fort`, `FortSiege` (commanders, barracks), `FortUpdater`, `SiegeClan`,
    `TowerSpawn`, `FortManager`, `FortLogistics`, `FortDoorman`, `FortCommander`, `Doorman`,
    `Defender`, `Tower`, `Artefact`, `SiegeFlag` (rest), `FameTask`.
19. **Player holders and social.** `Duel`, `CursedWeapon`, `ContactList`, `Couple`,
    `Mentee`, macros (3), shortcuts (2), `SubClassHolder`, `Radar`, `MovieHolder`, daily
    missions (2), `ArenaParticipantsHolder`, `Hit`, `PlayerAppearance`, `PlayerClass`,
    `AttributeType`, `Petition`, `PunishmentTask`, `Captcha`.
20. **Economy leftovers.** The 6 unaudited `actor/request/*`, `buylist/Product`, the rest of
    `Merchant`, `Warehouse`, `CommissionManager`, `TeleportHolder`, `AppearanceStone`, the
    enchant family (6; three partial), `DropProtection`, `ItemInfo`, `Options` (apply/remove),
    `VariationInstance`, `SchemeBuffer`.
21. **Vehicles, minigames, misc.** Boats, airships (3 + stat), shuttles (3), Krateis' Cube
    (4), Underground Coliseum (8), `RaceManager`, `Block`, `Fence`, `StaticObject`,
    `BroadcastingTower`, `Door`, `DoorStat`, and the remaining player tasks (including
    `DismountTask` and `WarnUserTakeBreakTask`, both not ported).

Not ported today: none. `actor/tasks/player/WarnUserTakeBreakTask` and
`actor/tasks/player/DismountTask` were ported in round 7 and `zone/type/NoLandingZone`
audited in round 14; round 17 re-checked all three against Java.
