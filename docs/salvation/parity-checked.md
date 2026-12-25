# Parity: what has been checked

The running list of what was compared with Java `368d1d560b0` line by line,
and how it came out. One line per thing checked. **matches** = found equal;
**fixed** = differed and was brought into line (date of the fix); **open** =
differs still, with the reason in `parity-audit-2026-12-22.md`'s status
section. "Checked" means both sides were read; "in client" is added only
where someone also tried it in a game client.

Add to this list whenever something is checked; do not remove lines.

## Movement and actions

| What | Result |
|---|---|
| Level-up sequence (`PlayerStat.addLevel`): HP/MP/CP refill, packets, skill list | fixed 2026-12-22 |
| Sitting down while moving (`Player.sitDown` at arrival) | fixed 2026-12-22 |
| Deferred actions: queued skill, move, equip after a cast or attack | fixed 2026-12-22 |
| Sit / stand 2.5 s guard (`_sittingInProgress`) | fixed 2026-12-22 |

## Kills, death, resurrection

| What | Result |
|---|---|
| Auto-loot of listed ids with `AutoLoot = False` (adena) | fixed 2026-12-22 |
| Exp/SP level-gap rule (`Attackable.calculateExpAndSp`) | fixed 2026-12-22 |
| Party exp: one payout per share, no squared damage fraction, over-hit, instance, 3D range | fixed 2026-12-22 |
| Raid exp without vitality or exp bonus | fixed 2026-12-22 |
| Who the drops are rolled for (top party's leader) | fixed 2026-12-22 |
| Ground drop scatter, raid drop announce, 15 s raid drop protection | fixed 2026-12-22 |
| Grouped and ungrouped drop roll (`NpcTemplate.calculateDrops`) | matches (held by `drop_parity_tests`); Java's per-line roll kept on purpose |
| Siege zone as free-death / PvP zone only while the siege runs | fixed 2026-12-22 |
| Karma, PK and PvP count inside an active siege | fixed 2026-12-22 |
| Lost-exp record cleared at each death | fixed 2026-12-22 |
| Cursed weapon / combat flag deaths: no exp loss, no drop | fixed 2026-12-22 |
| Karma cut by a quarter on death; reputation message on a kill | fixed 2026-12-22 |
| Killing or attacking another player's summon | fixed 2026-12-22 |
| Karma item drop: siege, NPC killer, scatter, message | fixed 2026-12-22 |
| Deaths with no killer (no penalty, no drop) | fixed 2026-12-22 |
| Revive clears the pending proposal; To Village flag in the Die packet | fixed 2026-12-22 |
| Pet resurrection HP/MP | fixed 2026-12-22 |
| Resurrection on a siege field (`targethandlers/PcBody`) | matches; battleground scroll let through on purpose |
| Restart points: chaotic, banned race, siege "other", jail, bad types, scatter | fixed 2026-12-22 |

## Shots and enchanting

| What | Result |
|---|---|
| Shot spent once per cast, only by skills that use it | fixed 2026-12-22 |
| Recharge after a cast and after a landed hit; cast-speed bonus | fixed 2026-12-22 |
| Charge dropped on weapon swap; out-of-shots packet and message | fixed 2026-12-22 |
| Summon auto-shots: confirm packet, count check, spiritshots; beast shots by hand | fixed 2026-12-22 |
| Crystals from a failed enchant; `getCrystalCount(enchant)` | fixed 2026-12-22 |
| Blessed scroll with blessed support item | fixed 2026-12-22 |
| Enchant gates: store / trade, mounted, casting; cancel result; firework | fixed 2026-12-22 |

## Economy

| What | Result |
|---|---|
| Every path that clears private-store mode (11 paths) | matches |
| Player-to-player trade: request, answer, add item, confirm, cancel | matches |
| Buy store list as the seller sees it (`PrivateStoreListBuy`) | fixed 2026-12-22 |
| Package-sale stores open for customers | fixed 2026-12-22 |
| Store title before the first store; owner-only echo | fixed 2026-12-22 |
| Sell manage list contents; walking up to a store; store spacing | fixed 2026-12-22 |
| Package sale partial counts; duplicate lines; failed second trade confirm | fixed 2026-12-22 (Java's own bugs) |
| Warehouse deposit and withdraw packets | matches |
| Empty warehouse, clan warehouse refusals and view privilege | fixed 2026-12-22 |
| Freight: active trade, cap against an online recipient | fixed 2026-12-22 |
| Mail send, read, cancel, lists | matches |
| Mail: COD messages, single reject notice, expired system mail | fixed 2026-12-22 |
| NPC buy, sell, refund | matches; refund stacks merge fixed 2026-12-22 |
| Multisell: NPC re-check, amount limit, enchanted ingredients, product enchant, window re-send, reputation order, worn copies, carry-over | fixed 2026-12-22 |
| Rates: XP/SP x100, adena x10 | set 2026-12-22 (config) |

## Party, clan, town

| What | Result |
|---|---|
| Party invite guard chain, timers, disband, leader hand-over, oust, loot vote | matches |
| Party loot rule on ground pickup; adena remainder; capacity filter; sweep | fixed 2026-12-22 |
| Party join line, coliseum refusals, leader change, declined invite | fixed 2026-12-22 |
| Clan create, join conditions, withdraw, oust, level-up | matches |
| Clan war: level, reputation costs, mutual declaration | fixed 2026-12-22 |
| Academy join penalty; non-ASCII clan names | fixed 2026-12-22 |
| Clan notice: sanitising, length, leader-only | fixed 2026-12-22 |
| Community board: routing, refusal texts, buffs, heal, favourites | matches |
| Community board: siege check, fake death, karma gate scope, drop chance format | fixed 2026-12-22 |
| Community board: region, clan list, clan home, notice pages | fixed 2026-12-22 |
| Gatekeeper routing, noble gate, siege and karma refusals, fees, half price | matches |
| Gatekeeper: dead player, fee messages, quest-zone buttons | fixed 2026-12-22 |
| Instance entry conditions, enter flow, persistence, countdowns, exits | matches |
| Leaving an instance by To Village, Escape, teleports, jail | fixed 2026-12-22 |
| Instance: logout timer, re-entry lockout, stale empty check, eject on death | fixed 2026-12-22 |
| Olympiad registration and defaults | matches |
| Kamaloka (19 templates) | ported 2026-12-22 |
| Page buttons with no script: Alexandria, Belas, Celestiel, Cerenas, Dinford, Fioren, Merlot, Statues, Zenya | ported 2026-12-22 |

## Quests and class changes

| What | Result |
|---|---|
| Tutorial (login hook, pages, voice) | matches |
| Q10330, Q10332, Q10333, Q10334, Q10335, Q10336, Q10337, Q10544 | match; Q10330's dead button and Q10544's journal flags fixed 2026-12-22 |
| `ClassTransferTalk` (village masters' transfer pages, all races) | ported 2026-12-22 |
| Q10331 Start of Fate, incl. the level-18 question mark and popup | matches; class-skip by crafted packet closed 2026-12-22 |
| Q10360 Certification of Fate | matches; any-class by crafted packet closed 2026-12-22 |
| Q10751, Q10752, Q10753 (Ertheia) | match; Q10752 pages and ghost, Q10753 rewind fixed 2026-12-22 |
| Q10472 (Ertheia dual class) | matches |
| Day of Destiny Q10341–Q10346 | matches; `classTransfer` gate fixed 2026-12-22 |
| Q10338 and the awakening masters | match; dual class let through 2026-12-22 |
| `Player.setPlayerClass`: message, subjob info, clan and friend notice | fixed 2026-12-22 |
| Noble grant: auto-get skills only | fixed 2026-12-22 |
| New subclass / dual class skill tree; switch strips buffs and cubics, shortcuts | fixed 2026-12-22 |
| Raina: gates, class lists, prices | match; cloak, certificate, ask 6, fee order fixed 2026-12-22 |
| Q10369 Noblesse: bottle button, hidden on main class, Eva's Avatar page | fixed 2026-12-22 |
| Quest window refusals (weight, inventory, 40 quests); log list on start | fixed 2026-12-22 |

## Second pass, 2026-12-22 night

| What | Result |
|---|---|
| Monster shots (`Npc.rechargeShots`, `<shots>`) | ported as Java writes them (rarely fire) |
| Blessed Beast Spiritshot; beast auto-shots off on unsummon; beast shot refusals | fixed 2026-12-22 |
| Fishing shots (`FishShots`, gold shot); fishing in store mode | fixed 2026-12-22 |
| Enchant messages and the +N announcement | fixed 2026-12-22 |
| `ConfirmDlg` parameter encoding (item name, NPC name, long, pc name) | fixed 2026-12-22 |
| Resurrection dialog (sm 1510) and its answer routing | fixed 2026-12-22 |
| ResurrectionSpecial's reviver (buff caster) | fixed 2026-12-22 |
| Town teleport scatter | fixed 2026-12-22 |
| Duel refusal in store mode | fixed 2026-12-22 |
| Freight to an offline recipient: stack merge, slot cap | fixed 2026-12-22 (refusal arrives late) |
| Multisell list with no `<npcs>` | fixed 2026-12-22 |
| Gatekeeper quest-recommendation pages; epic-transform block on every verb | fixed 2026-12-22 (Q00562 pages wait for the quest) |
| Board NPC trace: 500 ms before the marker | fixed 2026-12-22 |
| Class switch: per-class buffs and skill reuse (`storeEffect` / `restoreEffects`) | fixed 2026-12-22 |
| Class switch: per-class dwarven recipe book | fixed 2026-12-22 |
| NoblessMaster item cost and level | fixed 2026-12-22 |
| Vitality on a raid or grand boss kill (restores, gated by `useVitalityRate`) | fixed 2026-12-22 |
| Siege kill / death counters and `/siegestatus` | fixed 2026-12-22 (per siege) |

## Second audit, 2026-12-22 (`parity-audit-2026-12-22-round2.md`)

Everything fixed by 2026-12-23 except four deliberate differences, listed in
that file's status section.

| What | Result |
|---|---|
| Skill learning: lists, refusals, replaced skills, race skills at 85 | fixed 2026-12-23 |
| Skill enchant: awakened classes, item cost per step, window refresh, cooldown | fixed 2026-12-23 |
| Hennas: awakened dye slots, refusals | fixed 2026-12-23 |
| Crafting: manufacture shop list, `/generalmanufacture`, refusals | fixed 2026-12-23 |
| Augmentation: refusals, drop of augmented items | fixed 2026-12-23 |
| Attributes, item compound | fixed 2026-12-22 |
| Pets and servitors: restore, owner buffs, spawn packets, feeding, orders | fixed 2026-12-23 |
| Chat: alliance, group block list, instances, jail, ban | fixed 2026-12-23 |
| Friends and block list | fixed 2026-12-22 |
| Clan halls: auction schedule and rules, manager and door manager dialogs | fixed 2026-12-23 |

## Third audit, 2026-12-23 (`parity-audit-2026-12-23-round3.md`)

| What | Result |
|---|---|
| Castle sieges: lifecycle, schedule, registration, engraving, guards, HQ | fixed 2026-12-23 (28 findings; 1.6 UTC hours and 3.8 kept) |
| Fortress sieges: registration, countdown, start/end, combat flags, `TakeFort` | matches; siege 1.10 (owner PvP flag at the end) fixed 2026-12-23 |
| Olympiad: match flow, verdict, arena, packets, round and week clock, observer, manager, `/olympiadstat` | matches |
| Olympiad noble records across rounds; heroes (clan reputation, diary, skills, count) | fixed 2026-12-23 (13 findings; two Java bugs already not copied) |

## Fourth audit, 2026-12-23 (`parity-audit-2026-12-23-round4-*.md`)

| What | Result |
|---|---|
| Manor: periods, procurement, seed purchase, crop sale, sowing and harvest | fixed 2026-12-23 (27 findings) |
| Fishing beyond shots: refusals, cast, reel, end packets, rewards, zone poll | fixed 2026-12-23 (32 findings; CharInfo's last bob position left) |
| Commission auction house | matches |
| Item Auction: bids, refunds, end, auctioneer pages | fixed 2026-12-23 (18 findings) |

## Fifth audit, 2026-12-23 (`parity-audit-2026-12-23-round5-*.md`)

| What | Result |
|---|---|
| Boss scripts A: Antharas, Baium, Core, Orfen, Queen Ant, Valakas, Sailren, Frintezza, Beleth, Zaken, Baylor | visible findings fixed 2026-12-23; larger mechanics left (Antharas sandstorm and bombers, Baium's archangel skills, Sailren's intro, Frintezza's Scarlet sequence) and minor items, listed in the file |
| Boss scripts B: Anais, Freya, Istina, Kelbim, Kimerian, Lindvior, Octavis, Queen Shyeed, Ramona, Spezion, Tauti, Trasken | fixed or matching 2026-12-23 |
| Limit Barrier | removed 2026-12-23: Java's script is `@Disabled` |
| 30 quests below 10000 (lowest start level first) | fixed 2026-12-23 |
| 30 quests from 10000 up (lowest start level first) | fixed 2026-12-23 |

## Sixth audit, 2026-12-23 (`parity-audit-2026-12-23-round6-*.md`, round 5 bosses file updated)

| What | Result |
|---|---|
| Antharas: sandstorm and bombers, skill choice, cinematic, regen, Heart entry | fixed 2026-12-23 |
| Baium: creature-see threat, after-spell choice, archangel skills and targeting, awakening | fixed 2026-12-23 |
| Sailren intro, Frintezza's Scarlet sequence and finish, Valakas, Queen Ant curse, Baylor, Beleth, respawn spread in ms | fixed 2026-12-23; Valakas' target choice left |
| 60 more quests below 10000 (lowest and highest start levels) | fixed 2026-12-23 |
| 60 more quests from 10000 up (lowest and highest start levels), npc-less drops without champion bonus | fixed 2026-12-23 |

## Seventh audit, 2026-12-23 (`parity-audit-2026-12-23-round7-*.md`; coverage census in `coverage/`)

| What | Result |
|---|---|
| NpcString ids: every id the port sends checked against Java (`npc_string_ids.rs`) | one wrong id fixed (Q420) |
| The missing packets (pet view, party buff icons, short buff, ping, wear list and others) | ported; four partial, four n/a |
| The missing units: DoorAI, take-a-break notice, no-landing dismount, Wastelands, Gainak siege, Zofan, page NPCs, GM shift-click windows, two player actions, the voice bypass | ported |
| Quests batches 1 and 2 (61 quests) | fixed 2026-12-23 |
| Damage, trigger, trait and dispel effects (37) | fixed 2026-12-23 |
| Monster AI (AttackableAI and the NPC side of the AI) | fixed 2026-12-23; seven M items left, listed in the file |

## Eighth audit, 2026-12-23 (`parity-audit-2026-12-23-round8-*.md`)

| What | Result |
|---|---|
| Stats and formulas: the rest of `Formulas`, the 29 stat finalizers, `Stat`, `BaseStat`, `CreatureStat`, traits | fixed 2026-12-23 (NPC magic crit, magic accuracy and evasion, bow and dual hit timing, NPC shields, siege-flag regen and others) |
| `Creature` (6,119 lines) | fixed 2026-12-23; partial: movement leftovers listed in the file |
| Crowd-control and block effects (44) | fixed 2026-12-23 (start-of-landing work now waits for the land roll; AbnormalShield counter) |
| Heal, restore, buff and over-time effects (46) | fixed 2026-12-23 (CP message, MP drain, Phoenix Cubic J fix and others) |
| Quests batch 3: the Ertheia lines (30 quests), plus 10772's owl button | fixed 2026-12-23 |
| Templates: skill, NPC, item, player-class, experience, armor-set, cubic, transform and starting-kit loaders | fixed 2026-12-23; 10 items left, listed in the file |
| Memory of Disaster: Wirphy and Silvera are untargetable, so Java's chase never ends | J, fixed at merge: the script makes them targetable (`npc_set_targetable` now overrides a template flag, as Java's per-instance `setTargetable` does) |

## Ninth audit, 2026-12-23 (`parity-audit-2026-12-23-round9-*.md`)

| What | Result |
|---|---|
| HP, damage and the NPC side: the 11 status classes, the rest of `Attackable`, `Npc`, `Playable` | fixed 2026-12-23 (summon hits skipped CP, duels could kill, DoT damage lines, killable town NPCs, fake death kept hate, whole-number hate, `getHating`); partial: listed in the file |
| Skill runtime: `Skill`, `SkillCaster`, `BuffInfo`, `EffectList`, channeling, `AbstractEffect` | fixed 2026-12-23 (buff system messages, launch target list, buff/trigger/debuff pools, nothing lands on the dead, auras, herbs); left: the reflected-skill split |
| Session and enter world (network batch 1, 33 units) | fixed 2026-12-23 (subclass char list, random start point, intro video, HWID packet layout, double spawn on select, combat-time linger, login notices) |
| Info and status packets (network batch 2, 31 units) | fixed 2026-12-23 (heal numbers, danger icon, compass zones, non-visual transforms, live NPC speeds, per-viewer summon info) |
| Quests batch 4 (30 quests: Seven Signs, Freya hideout, 237–464) | fixed 2026-12-23 (step buttons only at their NPC, Q452 corpse search, double hate, flat ranges) |
| Town NPCs and services (36 scripts) | fixed 2026-12-23 (Arena Manager package, Race Track buttons, Sell Buff re-price bounds) |
| Shield of Faith on a summon: the transfer read a stat summons don't keep | fixed at merge: read off the summon's buffs (`npc_buff_stat`) |
| A `Folk`-typed NPC never fires `OnAttackableAttack`, so the Steam Corridor traps (19011/19012) can never arm | J, fixed at merge: a Folk still takes no HP or hate, but scripts that registered `addAttackId` hear the hit |
| `ExPledgeCount` sent the clan's total, not `getOnlineMembersCount()` | fixed at merge |
| A character on a subclass loaded with the base class's level for max HP/MP/CP | fixed after the merge |
| A reflected skill landed whole on the caster | fixed after the merge: continuous half on the caster, instant half on the target (Java's comment; its code also hits the caster, J) |

## Round 10 (2026-12-23)

Audits: `parity-audit-2026-12-23-round10-player-a`, `-player-b`,
`-combat-packets`, `-item-click-handlers`, `-skill-conditions`, `-player-ai`.

| What | Result |
|---|---|
| `Player` lines 1-8000 and `PlayerStat` | 31 fixed; see the two `player-*` audits |
| Movement, targeting, attack and casting packets (42 units) | 29 fixed, 9 left with reasons |
| Item and click handlers (handlers batch 4) | 20 fixed |
| Skill conditions (handlers batch 5) | 19 fixed |
| Player and summon AI, combat timers (core-ai batch 2) | 14 fixed |
| Ctrl-click attack mid-cast | follows Java since 2026-12-23 (user decision): the target switches, the attack is refused with `ActionFailed`, nothing swings after the cast. The earlier field-report behaviour (attack parked until the cast ends) is gone |
| Cursed weapon activation sent `EQUIPPED_S1` twice | fixed at merge: the equip path sends it once |
| Both `Player` audits rewrote `setReputation`'s broadcast | fixed at merge: kept `broadcast_reputation` with the relation cache, as Java |
| Quest choose window labels (Q10393 → NpcString 539301) | fixed (user): `Quest.getNpcStringId()`, a quest above 10000 takes id − 5000 |
| Passive skills' non-equipment conditions (`OpCheckSkillList`, `OpNotOlympiad`, `CheckLevel`, `OpCheckAbnormal`, `RemainHpPer`, ~80 conditions) | fixed in round 11 (`parity-audit-2026-12-23-round11-passive-conditions`): the gate evaluates every condition against the world, re-read on level change, Olympiad entry and exit, buff landing and finishing, skill removal and HP change. Clan and residence skills fixed in round 12 (`parity-audit-2026-12-23-round12-clan-passives-night`). Left: NPC passives, which bypass the pump |

## Round 11 (2026-12-23)

Audits: `parity-audit-2026-12-23-round11-player-c`, `-player-d`,
`-inventory-packets`, `-targets-scopes`, `-stat-effects`, `-world-data`,
`-passive-conditions`.

| What | Result |
|---|---|
| `Player` lines 8000-12000 (`isAutoAttackable`, `useMagic`, `canDuel`, observer, mounts, skill list) | fixed; see `player-c` |
| `Player` lines 12000-end and `deleteMe` | 9 fixed; see `player-d` |
| Items and inventory packets (net batch 4) | 8 fixed |
| Targets, affect scopes, affect objects (handlers batch 6) | fixed; see `targets-scopes` |
| Typed stat effects (handlers batch 7) | 7 fixed; Shadow Sense's night accuracy fixed in round 12 |
| World data managers (spawns, zones, doors, walkers; managers batch 2) | fixed; `territory_war_hq.xml` left |
| Passive skills' non-equipment conditions | fixed (round-10 row above) |
| Skill reuse line: Java sends the time left *only* for Focus/Raise Shield, its comment says the opposite | J, fixed at merge: every skill gets the line, except those two shields under Final Ultimate Defense (10017) |
| "Prevent monsters buffing playables" also dropped the player a script aimed a monster's good skill at (`Maguen.java` plasma never landed) | J, fixed at merge: the aimed target is exempt, sweeps still take no player |
| A `Folk` hazard NPC's harmful NOT_FRIEND sweep (Trasken's poison cloud, the Crystal Caverns fire) never hits a lawful player in Java | J, fixed at merge: a `Folk` caster's NOT_FRIEND takes playables |
| `isOnSoloEvent` was not ported, so Ceremony of Chaos fighters could not hit each other once `isAutoAttackable` read the event | fixed at merge: `Player::on_solo_event`, set by the ceremony |

## Round 12 (2026-12-23)

Audits: `parity-audit-2026-12-23-round12-items-a`, `-items-b`,
`-bypass-board-commands`, `-summon-gather-aggro`, `-item-conditions-timers`,
`-geodata`, `-clan-passives-night`.

| What | Result |
|---|---|
| Items A: inventories and equipping (core-model batch 9) | 7 fixed: bracelet/brooch dependants come off, ammunition follows the bow, store/hero equip gates, capacity rule |
| Items B: item, template, conditions (core-model batch 10) | 7 fixed: the "available" byte (unusable items show red), `flyMounted` vs wyverns, pets' condition reads, shadow mana on mail/auction items |
| NPC bypass, boards, user commands, missions, punishments (handlers batch 8) | fixed: `/unstuck` gates, jail timing and pages, chat-ban messages, board routing, tutorial links, NpcViewMod |
| Summoning, gathering, aggro effects (handlers batch 9) | fixed: hate effects skip non-attackables, GetAgro clan call, AddHate negatives (J, fixed), TargetMe only when landed, recalls refused from instances and scattered |
| Item conditions, item timers, daily missions (core-ai batch 3) | 3 fixed; shadow mana flag after an unequip inside the beat (J, fixed); talisman sub-levels left |
| Geodata engine (core-ai batch 6) | fixed: NW diagonal, rise limit, `AvoidObstructedPathNodes`, multilayer heights, 2D line rounding, A* path search; area sweeps include doors |
| Clan and residence passives, Shadow Sense | fixed: clan/residence passives go through the passive gate (leader-only 32123/32124); Shadow Sense +3 accuracy at night; leader handover re-checks (J, fixed) |
| `hate_takes_effect_once_the_calm_window_closes` failed the round-11 CI ~2% of runs | fixed on main: the fixture's damage tally armed the 1-in-500 "forget attackers" roll |

## Round 13 (2026-12-24)

Audits: `parity-audit-2026-12-23-round13-net-b5`, `-npc-world`,
`-skill-objects`, `-skill-trees-item-data`, `-stat-registries`,
`-utility-effects`.

| What | Result |
|---|---|
| Network batch 5: trade/mail holders, pets, compound and attribute layouts, bookmarks, dialogs | fixed: hasted pet speeds in the pet window, worn pet gear listed as equipped, dialog-answer routing (merc tickets, zone save), offline-exit gates, `PRIME_SHOP_GIFT` mail type, PC café counter at enter-world |
| The NPC world (core-model batch 11) | fixed: struck guards call the post, raid bosses no longer wander (grand bosses too, J, fixed), raid spawn music, instance spawns tagged before they show, `Monster.doCast` buff refusal (AI casts only: scripts like the Maguen plasma keep theirs, J, fixed) |
| Skill objects: cubics, traps, decoys, transforms (core-model batch 12) | fixed: cubic target/HP/range/reuse rules, heal cubic covers summons and skips the dead (J, fixed), real Confusion Decoy, transform gates (Gracia fliers, sieges) and side effects, `SkillLearn.column` read from `column` (J, fixed) |
| Skill trees, enchanting, item systems (managers/data batch 3) | fixed: talisman sub-levels (26 variants now grant their own effects), option passives get all effects, buy-list repeats replace in place, cursed-weapon level/save/second-pickup, `getAllAvailableSkills` ported whole, magic-blunt appearance (J, fixed) |
| Plain stat effects and the registries (handlers batch 11) | fixed: an effect with no `<amount>` no longer drops its buff, `MaxHp/MaxMp/MaxCp` `heal`, augment options build through the effect registry |
| Utility effects (handlers batch 10) | fixed: Scrolls of Escape and residence escapes scatter by `MaxOffsetOnTeleport`, fliers escape to town, `TeleportToNpc` hop radius, `ResetInstanceEntry` resets, `TeleportToTarget` zone revalidation (J, fixed), fame scrolls refresh the window (J, fixed) |
| Merge: 19 failures | the `Monster.doCast` gate had stopped script casts (Maguen plasma, Baium, Valakas, Antharas, Rifter…), moved to the AI path; fixture and count updates for the faithful cursed level, buy-list dedup and auto-learn max-level filter |

## Round 14 (2026-12-24)

Audits: `parity-audit-2026-12-24-round14-summons-pets`, `-zones-world`,
`-automation-handlers-flood`, `-pets-clans-daily`, `-npc-dialogs-messages`,
`-clan-admin`; plus a check of the chase re-aim cadence.

| What | Result |
|---|---|
| Summons and pets (core-model batch 13) | fixed: summon-type byte now Java's (servitor 1, pet 2; client check pending), revived pets stand up for onlookers, tamed beasts not attackable, wyvern out of feed in the air lands in town, owner re-sees its summon, PetManager-only evolve/exchange, summon speed boost |
| Zones and the world grid (core-model batch 14) | fixed: DamageZone stat names (Cruma, Tully hit for 200), castle traps/swamps only during a siege, arena and mother-tree messages, NoRestart at login, delayed wyvern dismount on siege fields, castle banish points, regions going dark reset their monsters, `isAffected` rules, territory HQ zones loaded; SiegeZone logout (J, fixed) |
| Automation, handler dispatch, flood protection (core-ai B4) | fixed: seed purchases were always refused (double flood charge), crystallize not flood-gated, flood refusals answer as Java, bypass first word case-insensitive, auto play/use/potion rules (700 ms play loop, Java defaults, target and buff checks; two J fixes) |
| Pets, clans, social, daily reset (managers batch 4) | fixed: pets' top-level exp read 0 (52 species), duel panel updates during the fight, a reset missed while down runs at boot, Olympiad saved every 30 min, pet defaults, crest/recruit boot clean-up |
| NPC dialogs, html, messages, scenes (network batch 6) | fixed: NpcSay NPC_GENERAL reaches 1250 not the region block, speaker display id, html wrapping, RequestLinkHtml checks, `come_here`/`pccafe_buy` bypasses, type-1 screen messages, SM byte param, 7 missing movies, shared movie skip votes (J, fixed), quest abort |
| Clan administration, crests, alliances (network batch 7) | fixed: clan rank in the pledge window, war progress and timer, alliance invite name and info layout, crest replace/size/save rules; re-rank privileges live, alliance dissolve clears every crest (J, fixed) |
| Chase re-aim cadence | the claim "Rust re-aims every 2 s" was wrong (both 1 s; the 2 s/3 s is the arrival range re-check); fixed the real gap: walk restarts and re-aims run on Java's 500 ms follow-task grid |
| Merge: 8 failures | fixtures caught up with ported behaviour: html wrapping, the 1250 say radius, teleports landing before zones revalidate, the 200 oust scatter, a 0-HP auto-use fixture |

Left items went to `backlog.md` (40 lines tagged `round14-`).

## Round 15 (2026-12-24)

Audits: `parity-audit-2026-12-24-round15-quest-api`,
`-quest-runtime-instances`, `-lifecycle-vehicles`,
`-residences-minigames-seasonal`, `-clan-recruit-pledge-v2`,
`-party-window-rooms`.

| What | Result |
|---|---|
| `script/Quest`, the quest API (core-model batch 15) | fixed: taking quest items says "disappeared", party kill credit picks among eligible members in range with equal odds (27 quests), a pending timer refuses a restart (Den of Evil reward), per-type reward rates, `giveItemRandomly` capacity, script drops scatter with protection, spawn helpers bring minions and routes |
| Quest runtime, instances, variables (core-model batch 16) | fixed: every `cond` write refreshes the NPC log list, same-state `setState` is silent, memo state only while started, logout drops timer holders, instance doors already in a state are left alone, spawn-group names ignore case, duration 0 does not destroy an instance, lenient event dates |
| Server lifecycle, login link, vehicles, schedules (core-ai B5) | fixed: shutdown countdown as SM 1, login server told DOWN at 60 s, abort keeps GM-only (J, fixed), stale countdown beats ignored, `PlayerInGame` on registration, hexid saved, `PlayerTracert`, ferries glide along each leg, `VehicleStarted`, Java's full cron syntax (two J fixes), durations with week/month/year |
| Residences, vehicles, minigames, seasonal (managers batch 5) | fixed: Monster Race paid the mirrored lane, race announcements as system messages and sounds, ferry announcements reach the 20,000 radius, an offline member's circlet is deleted, raid event drops follow AutoLoot |
| Clan recruitment board and pledge V2 (network batch 8) | fixed: accepting an applicant needs the invite privilege and checks the rejoin wait and member cap, open joining only on open listings (J, fixed), live applicant level/class, a dissolved clan leaves the board |
| Party window, rooms, adena distribution (network batch 9) | fixed: a pet's party row shows its own level and name, room creation packet order, room invite answers for an offline target, clan/alliance inviter busy message order |
| Merge: 3 failures | the lifecycle pass had reverted the port's purge of expired characters in the login count; restored (J, fixed). A Seed of Destruction fixture and a ferry waypoint literal caught up |

Left items went to `backlog.md` (25 lines tagged `round15-`).

## Round 16 (2026-12-24)

Audits: `parity-audit-2026-12-24-round16-clans`, `-castles-forts`,
`-admin-services`, `-skill-progression-windows`,
`-cc-duels-side-systems`, `-vehicle-minigame-packets`.

| What | Result |
|---|---|
| Clans, clan wars, village master, command channel, clan halls (core-model batch 17) | fixed: pledge class for clan levels 12–15 and 0–3, the noble (5) and hero (8) pledge class floor, leader handover refreshes clan windows and uses the 24-bit privilege mask, reputation crossing 0 says so, `AltClanLeaderInstantActivation`, CC room packet order, a stale clan hall lease check no longer charges early. Clan war's state machine matched (the swapped Java flags item closed) |
| Castles and fortresses (core-model batch 18) | fixed: castle side skills (Knight of Splendor / Protection of Light and the Dark pair), castle functions survive a restart, a replaced function period is not charged again (J, fixed), upgraded gates spawn at their upgraded HP, only registered attackers hit towers, Defenders call nearby guards, siege guard attacker rules, no idle animations for siege NPCs |
| Admin, moderation, services, infrastructure (managers batch 6) | fixed: BAN sets access level -1, offline buff shops saved and restored, restored shops sit, sell-buff board menus, next-id seed covers clans/ground items/mail, summon action ids, bot report and petition rules, punishment replace, premium expiry task, custom mail, Java's DB cleanup order plus `cleanTimestamps`, restart notice at login, starting exp (J, fixed) |
| Skill, shortcut, macro and progression windows (network batch 10) | fixed: a used-up item leaves the shortcut panel, `ExStorageMaxCount` field order and config values, SkillList/SkillCoolTime order and filters, shot disarm on shortcut delete, macro name and length rules, mentee order, Sayune logout position (J, fixed) |
| Command channel, duels, alchemy, monster book, factions, raid info (network batch 11) | every layout matched; fixed: CC forming right reads the player's pledge class, doubled CC join messages (J, fixed), ousting a party member of your own party (J, fixed), surrender during countdown ignored, duel panel only on CP/HP change, alchemy unknown item ignored |
| Vehicle, mini-game and event packets (network batch 12) | every layout matched; fixed: a ferry's deck is a peace zone (Java's counted flag leak, J, fixed), riders stand at the boat's position, boarding and stepping off answer and check range as Java, deck-walk refusals for boats, airships and lifts |
| Merge: 9 failures | the new ferry tests' fixture sailed at once (one dwell stage), an unseeded 5% cemetery roll (flaky, now seeded), and a persistence test whose past instance time the new boot cleanup deletes |

Left items went to `backlog.md` (19 lines tagged `round16-`).

## Round 17 (2026-12-24)

Audits: `parity-audit-2026-12-24-round17-player-holders`,
`-economy-leftovers`, `-vehicles-doors-misc`,
`-beauty-contacts-gm-packets`, `-map-info-premium-packets`. This closes the
core rounds (model, managers, network, core-ai) except the login server.

| What | Result |
|---|---|
| Player holders and social (core-model batch 19) | fixed: the duel lifecycle (Java's 3 s / silent 20 s / 3-2-1 countdown, result before ExDuelEnd, surrender at the next check, kneel and end 5 s later, team auras, no vitals restore on cancel, leaving the party mid-duel; party duel decided at the last member, J, fixed), cursed weapon drops (Java's exclusions, scatter, 15 s reservation, looter's region, mounted pickup), macro cut at 255 characters, petition ids from the pool, chat-ban visual at login |
| Economy leftovers (core-model batch 20) | fixed: AttackTrait/DefenceTrait augment options (1,012) now apply, a re-applied option keeps one copy (J, fixed), the template enchant limit always checked, per-item scroll groups, Java's 15 s drop protection on every NPC drop, merchants/warehouses attackable by monsters, gatekeepers busy during their castle's siege, buy-list item info, clan reward lock |
| Vehicles, doors, minigames, misc (core-model batch 21) | fixed: door max HP with the castle upgrade ratio everywhere, `Door.isAutoAttackable` (owners, showHp, NPCs), broken gates stay shut but passable, walls hurt only by siege weapons, ferry headings, Krateis' Cube timings and checks, Coliseum kill/tower/teleport rules, Monster Race ticket messages and a ticket-19 crash (J, fixed), observation tower pages, illegal-action punishment captures the offender |
| Beauty shop, contacts, petitions, GM packets (network batch 13, first half) | fixed: `ExConfirmAddingContact` opcode FE:D3 (Java writes the auction command's D2; J, fixed — needs a client check), GM panes use the stored name, clan rank, the full skill list, red item rows and Java's exp fraction; empty `//` answers; petition notice order |
| Map, info, premium, observation windows (network batch 13, second half) | every layout matched; fixed: the instance zone window names the instance the player is bound to, premium withdrawals drop overflow at the feet |
| Merge: 2 failures | the frightened orc's bribe stacks are protected through DropProtection, and the cursed drop announce uses the looter's position (Java) |

Left items went to `backlog.md` (14 lines tagged `round17-`).

## Round 18 (2026-12-24)

Audits: `parity-audit-2026-12-24-round18-missing-scripts`,
`-class-skill-npcs`, `-kamaloka-kartia`, `-castle-fort-scripts`,
`-r18-bosses-seeds`, `-admin-characters`. First scripts/admin round.

| What | Result |
|---|---|
| The six "missing" scripts (scripts batch 17) | already ported in round 7; audited: Gainak's war now reaches summons and NPCs, a battlefield logout during the war goes to town, the Wastelands shout carries 1,000 |
| Class and skill NPCs, Talking Island core (scripts batch 2) | fixed: Monk of Chaos, Trandon and Healer Trainer resets now remove the skills' effects and shortcuts, Harnak's seals can be released (J, fixed) and count down per seal (J, fixed) |
| Kamaloka and Kartia (scripts batch 3) | all 19 Kamaloka templates matched; fixed: Incarnation clones follow the summoner's next target, Kartia boss minions from the boss parameters (party bosses call none, datapack as written), Nightmare Kamaloka re-entry message to the others only |
| Castles, fortresses, clan services (scripts batch 4) | fixed: the lord's cloaks, negative treasury withdrawal (J, fixed), chamberlain/door manager act on their own castle's doors only, siege guard click rules, Wyvern manager (Valens, the siege refusal, SM 1249), Clan Trader rights (J, fixed), Clan Advent not saved with buffs (J, fixed) |
| R18 raid bosses and the Seeds (scripts batch 5) | fixed: suicide skills kill the NPC caster (core), Frintezza's suicidal soldier counts (J, fixed), Valakas's target choice and entry counter reset (J, fixed), Helios's in-combat gate, Balok drains a warden once, Teredor's whole-percent bands and far poison, Energy Seed close timer (J, fixed) and boot state |
| Admin: characters and moderation (admin A1) | Java's character windows and setter rules, the punishment console and shortcuts (plus `//ban_hwid`), the AdminMenu panel, `//online`, server commands, `//reload` sections; seven Java bugs fixed (`//diet off`, `//server_list_age`, `//repair` moving every item, …); port-only aliases (`//ban`, `//chatban`, `//stats`, …) removed — none is in AdminCommands.xml |
| Merge: 4 failures | two Teredor fixtures (the strike helper's extra point; the real-target roll ahead of the poison roll), a setclass test that could pick the current class, and an unseeded Helios test (flaky, now seeded) |

Left items went to `backlog.md` (11 lines tagged `round18-`).


## Round 19 (2026-12-24)

Audits: `parity-audit-2026-12-24-round19-story-raid-instances`,
`-pailaka-seven-signs`, `-outposts-wild-areas`, `-caverns-chambers`,
`-late-areas`, `-admin-stats-items-skills`.

| What | Result |
|---|---|
| Story and raid instances (scripts) | audited 9 rows; the left items are minor presentation and AI desire differences |
| Pailaka and Seven Signs instances (scripts) | audited 16 rows; Evil Incubator, Belis, Rune Castle and Necropolis matched apart from the listed waves and caster skip |
| Outposts and wild areas (scripts) | audited 20 rows; fixed: the Ancient Egg's call reaches only visible Attackable-class NPCs within 500, Primeval Isle dinosaurs spawn with their multiplier, the Trex hunt kills its prey |
| Caverns and chambers (scripts) | audited 14 rows; Chambers of Delusion chest call and Ashen Shadow exit timing left |
| Late areas (scripts batch 9) | fixed: Four Sepulchers entry (pages send `ENTER`/`OPEN_GATE`; entry minutes 55–59, hh:55 shouts, weight check, gates reset each entry (J, fixed)), Venom's siege-only teleports and marks (J, fixed: the 250 measured before the teleport), Krateis' Cube respawn by the revive shares (`do_revive_power`) |
| Admin: stats, items, skills (admin A2) | Java's target rules and lines for skills, buffs, effects, hide, heal/res/kill, exp/level, items, superhaste/gmspeed, transform/ride; the skill browser; nine Java bugs fixed (`//heal` radius, `//remove_skill` refresh, …); the vitality lines, ride refresh and `//premium_*` target fallback kept (user-requested) |
| Merge: 12 failures | Primeval fixtures (template type, a fresh spawn's TargetRef), a feign-death test seeded; admin fixtures moved to Java's rules (`//hide on`, a target for `//setteam`/`//transform`/`//add_skill`, the give_item_to_all confirm, an enchantable item and id pool for `create_item`) |
## Not yet checked

The remaining quests (each round 5 and 6 file lists which it covered),
Valakas' target choice, `DoorAI` (a struck door calls the siege defenders; not
ported), and the "Not covered" / "Not reached" lists of each audit. A full
coverage census of the Java tree is being written to `docs/salvation/coverage/`.

Everything the audits left open is collected in [`backlog.md`](backlog.md), to be done right after the parity rounds.

## Round 20 (2026-12-24)

Audits: `parity-audit-2026-12-24-round20-dragon-valley-small-areas`,
`-balthus-knights`, `-events-ceremony-of-chaos`, `-small-area-scripts`,
`-talking-island-folk`, `-monsters-servitors-vehicles`, `-admin-world`.

| What | Result |
|---|---|
| Dragon Valley and small areas (scripts batch 11) | audited 39 rows; fixed: called dead and risen knights attack the killer, summon animations, Theorn's light/darkness roll direction and lines, Mithril crystal off its spots, Lykus, the Servant's Ghost |
| Balthus Knights (scripts batch 12) | Antharas' Nest knights now hold back the young dragons (J, fixed: Java's Folk cast kills the task); Tariah, Stig/Herphah spell weights, companions start at 3 s, Elena's own heal timer, Q10555/Q10553 gates |
| Seasonal events, Ceremony of Chaos, TvT (scripts batch 13) | fixed: TvT level 85, 1,000,000 Adena, Salvation's buff set, forfeit, parties, late sign-ups (J, fixed); Ceremony fight on the arena's time; event drops to the last attacker; event dates through the pinnable clock |
| Small area scripts with their own file (scripts batch 14) | fixed: ToI vortex stones 4401–4403 at 10,000; Eilhalder only at night; Rooney and Cruma Tower ported (Q617/Q901 playable); frightened orcs keyed per orc; baby pets cast through the cast intention; Plains of Dion helper call in 3D and in-instance |
| Talking Island folk (scripts batch 15) | all 50 units, 130 NpcString ids matched; fixed: El speaks (was unported), tavern employees not talkable and heard by all who see them, companions follow from spawn |
| Monster behaviours, servitors, spawns, vehicles (scripts batch 16) | fixed: FleeMonsters' Salvation list, Scarecrow and Gordon ported, ferries wait off a busy harbor with the delayed line and ship sounds, Gludio–Gracia airship at its points' speed; PolymorphingAngel (Interlude-only) removed |
| Admin: world (admin A3) | Java's spawn, delete, recall, teleport, door, geo, zone, instance and PForge commands and lines; `//circlespawn`, `//delete_group`, `//multisell`; offline `//recall` moves the character in the DB; four Java bugs fixed; port-only `//zones` removed |
| Merge | one test fixture (the off-spot Mithril crystal answers no first page) |
| CI on main | two schedule-dependent tests fixed at the cause: the quest robot's world is seeded (Q10844's 50 % box), Krateis' Cube reads `World::now_millis` (a run at 05:26:50 UTC shut the window) |

## Round 21 (2026-12-24)

Audits: `parity-audit-2026-12-24-round21-admin-residences-clans`,
`-admin-bosses-events-quests`, `-voiced-commands`,
`-shiftclick-user-actions`. Last handler round: every scripts and handler
unit is now audited or n/a.

| What | Result |
|---|---|
| Admin: residences and clans (admin A4) | castle `setOwner`/`takeCastle` through the shared `Castle.setOwner`/`removeOwner` code, Java's clan hall pages and actions, Salvation's `//pledge`, `//clan_info`, `//clan_changeleader`; six Java bugs fixed (`//removeattacker` removed the GM's clan, …) |
| Admin: bosses, events, quests (admin A4) | Antharas/Baium grand-boss buttons run the scripts, boss zone player counts, `//cw_add` on a cursed target absorbs the weapon, Java's `//quest_info` page, `//show_quests` on every NPC hook, `//setcharquest` as Java's setQuestVar; the cursed-weapon panel redraw kept (J, fixed: Java's window goes stale) |
| Voiced commands (admin A4) | ChatAdmin with Java's checks and lines and its right read under the `admin_` key (J, fixed: Java's lookup lets only the top level pass); AutoPlay's pages, filters, paging and login/logout persistence; banking inventory update; premium floats; the voice bypass runs the handler with Java's split |
| Shift-click, user actions, voice bypass | matched; fixed: door/static shift-click resend `ValidateLocation`, decoys answer no shift window, `//fakechat` answers (was marked n/a; a bare one gives the usage, J, fixed) |
| Merge | voiced test fixtures (goldbar id pool, a page left undrained), the castle test reads the target's refusal, `removeSiegeClan` persists unconditionally as Java |
| CI on main | e2e login retries on `PlayFail` until the game server is registered (a loaded runner took longer than the fixed 600 ms) |

## Round 22 (2026-12-24)

Audits: `parity-audit-2026-12-24-round22-quests-b5-classic-chains` to
`-b12`. Quests batches 5–12, 233 quests compared whole against Java, html
buttons included.

| What | Result |
|---|---|
| B5 classic chains 40–64 (29) | 371's level page named a missing file (V, fixed); 139's reward button paid at any step (J, fixed); each page answers only at its own NPC across all 29; 386's party draw as Java's list; 482/762 offers after reset; 483's tenth blood sound |
| B6 / B12 (31 / 26) | merged earlier this round (see their audits) |
| B7 Hunters' Guild, Garden of Genesis, Orbis (30) | 665's one draw over both missions, 10312 party range (J, fixed), 462/466 sounds |
| B8 Seeds, Tauti, soul bottles (31) | Zenya's class check first, Keucereus/Fergason step pages, no-quest page for events without state in eleven quests |
| B9 Exalted road, Atelia (31) | 10812's proof count, 10853/10883 single kill list, 10568/10569 taker's list (J, fixed), 181 sounds |
| B10 mixed leftovers 60–99 (27) | 663's win streak could never pass one win (V, fixed), its ninth card was never dealt (J, fixed); 146's chooser label, 645/902 ranges, 905/10504/10505 button gates |
| B11 Balthus, Best Choice, Blacksmith's Soul (27) | 10355's Enchanted Valley list as Java's; new `on_item_create` hook fired by alchemy for 10766/10767; 10594's log at login; 10282's done page |
| Merge | `.dupes-ignore.toml` header lost in a both-sides merge (TOML broke the dupes check); the quest robot hunts without death drops (auto-loot filled the bag on 10355's 3,000 kills); 10853/10883 send the full list after the `cond` write's empty one, as Java's order; 139/10504 tests follow the step gates |


User decisions (2026-12-24, after round 22): Q756 keeps the port's Lesser
Zahak drop of Zahak's Petra; Q10447's stray key is 3 % (Java's
`getRandom(100) < 0.03` meant three in a hundred); Q10355's step 7 counts
every monster the Enchanted Valley spawns (J, fixed: Java's `NYMPH_MONSTERS`
leaves half of them out).

## Round 23 (2026-12-24)

Audits: `parity-audit-2026-12-24-round23-backlog-*` (ten slices). The
backlog round: 368 open backlog items split across ten agents, each
compared against Java again and fixed or kept; the backlog was pruned of
the fixed ones and the rest re-recorded.

| What | Result |
|---|---|
| Admin (22) | `//setclass` resets the skills and fixes Kamael/Ertheia sex as Java; `//gmspeed` sets fixed speed values; `//delete_item` searches offline shops; NpcShiftClick cells printed as Java (run speed and collision as doubles, Salvation intention names) |
| Bosses/instances (40) | Sailren counts every wave kill and Anais gives back the furnace count (J, fixed); Eilhalder reads `isInCombat`; party duel spawns per half and closes its arena when decided; a TvT stop cancels every phase timer; Istina's battle teleport answers in any status |
| Items/data (45) | equipped items reloaded on a class switch; hero items unworn at restore; restored z snapped to geodata; duplicate item 48133 resolved by file order; variations checked against options; clan-hall doors that do not exist dropped |
| Network A (34) | NPC auto-attack start/stop packets; ValidatePosition blink flag; trade rows carry no mana or time; first-talk listeners answer before the chat window |
| Network B (33) | silent target refusals (`Others`, `Summon`, `Ground`); the client checks left for the user (summon type byte, type-1 screen message) |
| NPC/AI (47) | FOLLOW intention for a second click on a peaceful player or another's summon; random animation on talk; the attack-timeout return follows Java's `isInCombat` read after the ACTIVE switch |
| Other A (31) | a speed change reaches the walk leg in progress; a RealDamage kill of an Olympiad fighter falls (J, fixed); stale class buffs removed at login (migration `m20261224_000001_stale_class_buffs`) |
| Other B (31) | mount feed chain stops and restarts with its own token, a revive keeps the food (J, fixed); `_bbstopics` opens the memo board (J, fixed); expired clan penalties cleared on schedule |
| Quests (37) | `checkIfInRange` for quest bypasses; stale accept buttons answer as Java; proof sounds; Q10569 kept one-time (J, fixed) |
| Skills (48) | magic crit rolled per damage/heal handler; `attachSkillList` stance skills; Inner Rhythm's party target and the vitality peace-zone exit bonus (J, fixed); ClassChange runs 500 ms after the cast |
| Merge | the passive-conditions gate on started skills kept (J, fixed: Java starts a failing passive's triggers); a second click on a peaceful player sends one ActionFailed; Player/Summon shift-click retarget only a new target; an unknown `//delete_item` id answers "Item doesn't have owner." (J, fixed: Java's NPE); tests re-pinned to the per-handler magic crit |
| Scroll of Escape: Ketra Orc Outpost | 37035–37037, 37039, 37040 had no item handler in the datapack (Java does nothing on use); they now cast their teleport skill as every other destination scroll (J, fixed) |

## Round 24 (2026-12-24)

Audits: `parity-audit-2026-12-24-round24-backlog-*` (nine slices). The
second backlog round: the open backlog split across nine agents, each item
compared against Java again and fixed or kept; the fixed lines were pruned
and the rest re-recorded, with the new findings added.

| What | Result |
|---|---|
| Admin | GM permanent spawns written to `data/spawns/Others/*.xml` as Java does; `//recall_npc` re-creates the spawn at the GM; `//gmspeed` on an NPC fixes its speeds at template base × the multiplier |
| Bosses/instances | the Venom gatekeeper no longer respawns and is deleted every minute while Venom is dead; Apherus's prison and the Seed of Annihilation ways move summons and NPCs too; the Sel Mahum campfire, the Story of Freya/Tauti fights and the Pailaka Rune Castle follow Java; grand bosses keep position and full HP/MP at death and a respawn leaves no second timer; an airship's flight time follows a mid-flight speed change; castle defenders are read from the player's own siege flag |
| Items/skills | 53 items whose skill fixed the double spend (`ItemData::fix_item_skill_actions`); buff messages carry the skill's sub-level |
| Network A | the arrival `MoveToLocation` for every mover and an attackable's once-a-second chase resend; an item click drops a target over 3000 in Z |
| Network B | the owner's item rows filter the visual id and write the available byte; NpcSay reaches every known player; skill names with a display id go as text; NPC StatusUpdate sends MP only when it changed; MagicSkillUse carries the reuse delay; party and clan/alliance invites keep separate slots |
| NPC/AI | a struck mob thinks inside the blow and enters attack stance on the first hit; a core-AI-off monster still scans, walks home and wanders; NPCs revalidate the water zone; siege defenders refuse each other's hate; Kamaloka minions respawn whoever killed them; scripts' returnHome as Java |
| Other A | aggro scans use the object form of canSeeTarget; the siege fame chain is generation-tokened; the polearm sweep hits doors; the bow branch of calcAtkBreak; a player's direct walk takes the geodata floor; the Attackable layer-jump guard |
| Other B | the ServerBypass flood protector; the scheduler cancels without a heap rebuild for despawn groups and day/night; freight to an offline recipient waits for its preview; `is_alpha_numeric` shared |
| Quests | about 185 scripts: one-time starts from CREATED (J, fixed: Java restarts on a repeated button), item listeners (`ON_ITEM_CREATE`, `ON_PLAYER_ITEM_ADD`) end of tick; zone scripts that hear NPCs |
| Merge | one arrival broadcast (Network A's) and Java's two-step walk z kept from the two overlapping ports; `onActionAttacked`'s first-contact hate (+1 for an attacker not yet on the list) added, and the lone-monster `onAssist` that stood in for it removed (Java calls it only when `hasMinions()`); quest timers cancelled when their NPC leaves the world (`stopQuestTimers`) instead of refused at fire time, so a timer started after the NPC is gone still fires as in Java; the unarmed UserInfo attack range is the fists' 40 (`getActiveWeaponItem` never null); tests re-pinned to the think inside the blow |

## Round 25 (2026-12-24)

Audits: `parity-audit-2026-12-24-round25-backlog-*` (seven slices). The
third backlog round: the open items that need no user decision, split across
seven agents; the fixed lines pruned, the rest re-recorded with the new
findings.

| What | Result |
|---|---|
| Admin | `//cast` goes through `doCast`, `//castnow` resolves its target as Java; `//setundying`/`//setinvis`/`//ave_abnormal` reach NPCs and summons; `//delete` of a db-saved boss drops its respawn record; `//add_level` on a servitor; `//quest_info` timer rows; `//zone_check` castle and flag points; `//cw_add` to a rider who cannot dismount drops the weapon at their feet (J, fixed); a restart countdown exits with status 2 |
| Bosses/instances | grand bosses keep `respawn_time`, Kelbim quakes only from his timer; airship helm click and captain info order; the mercenary ticket's repeat `ValidateLocation`; `spawnAnimation` parsed; Nerva doors, 571–573 kill log, Istina's tie, Balok's imprison, the Tauti hunt, the Mithril Mine buff and Maguen's guard as Java; NPC script zones behind Java's 100/300 revalidation distance |
| Network | the per-player html action registry (bypasses and links only from a page that offered them, range-checked to its NPC); NPC MP spends broadcast status and a door hit sends only the door's packets; refused item click held as an item target; the race visual-id filter on another player's trade, store, mail and commission rows; headed teleports |
| NPC/AI | a struck monster re-targets its most-hated at once (AI target kept); isInCombat reads the attack stance; a Defender struck by a Defender still reacts; NPC teleports ground z and add 5; the chase resend throttle survives a speed change; Java's no-path fallbacks (grid search, straight move, dangerousFall, water clip); NPC regen phased from the first HP loss; quest timers keyed (quest, name, npc, player), player-less and repeating |
| Other | Java's per-tick movement fraction (arrival a collision radius early, truncated positions); residence payments armed only after the clans load (a payment due at boot no longer counts as unpaid); character, pet and ticket names through `isAlphaNumeric` and `CnameTemplate` |
| Quests | Saving Santa's four lost-round lines (J, fixed); stale accept re-presses answer as Java across the shared and if-chain quests, gifts kept one-time (J, fixed); a split trade stack is a new item; Q454's struck soldier |
| Skills | NPC transforms (ChangeBody, Transformation, the `isNpc` branches, `NpcInfo`'s transformation block); a bare-handed player attacks as Java's fists (`NONE`); auto play follows the party leader; auto use casts servitor and pet skills; the swamp slows summons |
| Merge | the game thread receives `Server.ini` (it ran on `ServerConfig::default()`: pet names were refused on every server, `MaximumOnlineUsers` read 0); `Attackable.addDamage`'s walker stop; NPC invisibility keeps a GM's target; one item-target component; `//quest_info` on the new timer store; the summon swamp check behind the zone distance filter |

## Round 26 (2026-12-24)

Audits: `parity-audit-2026-12-24-round26-backlog-*` (four slices). The fourth
backlog round: the remaining open items that need no user decision; the
fixed lines pruned, the rest re-recorded with the new findings.

| What | Result |
|---|---|
| Skills | the buff list keyed by (skill, caster) as Java's one `BuffInfo` per pair: two casters' subordinate copies coexist and expire apart, every consumer moved (expiry tasks, tick chains, exit effects, buff messages, steal); an NPC's attack type and weapon masteries from its template; flying transforms skip geodata and the ground snap, an untransformed NPC thinks at once (J, fixed: a flying template is grounded by Java's untransform) |
| Movement | the player attack chase is `directMove` (clamped, IDLE when blocked point-blank); cast/follow/pick-up/talk chases pathfind through the path worker; `ARRIVED_REVALIDATE` on every leg over 3 s; a `FriendlyNpc` and an NPC in an inactive region move off geodata; `NpcAi.target` replaces the stand-in pawn target; `doCast`'s moving-attackable refusal compared, matches |
| World/instances | 3D world regions (16 layers of 2000 units, `calculateRegionZ`; J, fixed: z = 16000 stays in the top layer); MinionRespawnTask revives the same minion object after its corpse decays; a held ground-item target released when the item leaves; `TradeStart` availability byte and the hero diary's object id 0; instance enter headings; Maguen's strict `< 100`, Balok teleports a dead prisoner |
| Admin/other | UserInfo partial masks for titles, reputation, vitality, rooms, wars, clan creation, beauty shop and hennas; `//setundying`/`//setinvis`/`//ave_abnormal` and FightCalculator on doors; boot order compared (the Rune gatekeeper now leaves when Venom is dead at boot); sub-pledge clan skills restored, applied per sub-unit and listed as squad skills |
| Merge | the Cruma lift's world region follows it between height layers (`setXYZ`) |

## Round 27 (2026-12-24)

Audits: `parity-audit-2026-12-24-round27-backlog-*` (three slices). The fifth
backlog round, the last before the user's decisions; plus run-to-run
determinism for the suite.

| What | Result |
|---|---|
| NPC/combat | `Npc.getActiveWeaponItem()` is null: an NPC archer has no reload wait, the ranged damage mods, arrow cover, the cancel-by-hit bow branch and the soulshot grade follow (a pet's own weapon counts); a summon thinks at once after untransforming; a plain routed chase re-aims only at its think; the heal/buff rungs set the AI target; an NPC with nothing to walk goes IDLE, a re-path onto the route's own cell is refused |
| World/network | off-grid objects disposed as Java (J, fixed: no recursion when the last position is off the grid too), spawns and teleports pulled 5000 inside; henna changes reach onlookers; a GM gets a hidden door's StaticObjectInfo; buffs landing and leaving send only the changed stats' UserInfo blocks (J, fixed: Java's diff marks nearly every stat) |
| Admin | `charinfo`'s player intention reads IDLE where Java's PlayerAI turns every ACTIVE into IDLE |
| Merge | **summons now run their SummonAI on a live server** (the monster-AI gate turned every Servitor/Pet template away, so they never went back to the owner, fetched or walked up to an ordered skill); `onRecalculateStats`' servitor recompute runs even when no owner stat moved (Servitor Share) |
| Determinism | game state hashed with Fx (deterministic) instead of RandomState; the NPC AI's incidental draws come from the seeded world rng past the forced-roll queue; test worlds start from a fixed seed. Fixes the Octavis and melee-kill flakes at their cause |

## Round 28 (2026-12-24)

Audits: `parity-audit-2026-12-24-round28-backlog-*` (two slices). The user's
2026-12-24 decisions carried out, plus the round 27 leftovers.

| What | Result |
|---|---|
| Combat/AI | the leash walks the mob home (MOVE_TO the spawn, HP/MP restored once if configured, no think on the way, a hit inside the range turns it back, ACTIVE on arrival), no teleport; AttackRequest on an unselected target only selects it (the second attacks); a pet's own weapon feeds its bases, blow crit, dragon defence, on-crit procs and weapon conditions (J, fixed: no doubled base for a stat the weapon lacks); a plain routed chase checks range only at its think; a sub-unit NPC move arrives at once (`moveToLocation`'s first gate) |
| Macros/quests/admin | SHORTCUT macros accepted (the port-only refusal dropped); Q493 kill credit without the extra range gate; Q454 a soldier struck on the way still arrives (J, fixed); Q623 a 940–999 roll pays the adena/XP prize (J, fixed); the admin grid files use `world.rs`'s constants |
| Merge | the leash test strikes inside the leash range (struck beyond it, Java's own `thinkAttack` sends the mob home again) |

## Round 29 (2026-12-24)

Audits: `parity-audit-2026-12-24-round29-backlog-*` (two slices).

| What | Result |
|---|---|
| AI/quests | a chase whose target is already in reach arrives at once and still announces the move; a sub-unit NPC arrival runs all of `onActionArrived` (skipped while casting, a route goes on to its next point, a leg under way is dropped, a pawn chase sends StopMove; J, fixed: a walker waiting at its node does not skip one); Q493's log list goes to the killer once, as `Quest.addKillId` sends it |
| UserInfo | passive refreshes (equip, dyes, skill learn, subclass, cursed weapon, HP- and world-gated passives, enter-world), the night flip, options and clan passives send the masked UserInfo of the stats they moved, plus CharInfo to onlookers; an option's own stat buff now sends one at all; ability learn, leader handover, equip, level change and transforms keep Java's full UserInfo |

## Round 30 (2026-12-24)

Audit: `parity-audit-2026-12-24-round30-backlog-tail.md`.

| What | Result |
|---|---|
| Arrival | the movement-tick NPC arrival shares `onActionArrived` with the in-place one: skipped while casting, the next route point, `clientStoppedMoving`'s StopMove after a pawn chase, MOVE_TO → ACTIVE and the think (J, fixed: a mover casting at a route point is walked on, not left stuck) |
| UserInfo | the expertise refresh sends the masked UserInfo + CharInfo before the skill list; the weight refresh sends the masked UserInfo, EtcStatusUpdate and the full UserInfo as `refreshOverloaded(true)`; the quest attribute and admin skill-removal paths compared, match |
| Merge | the movement-tick arrival picks NPCs by their `Npc` component, not by object-id range |

## Round 31 (2026-12-24)

Audit: `parity-audit-2026-12-24-round31-backlog-tail.md`.

| What | Result |
|---|---|
| Stop-move | `clientStoppedMoving` shared by NPCs and players: a player's chase leg ends with StopMove (self included), skipped while casting; `stop_movement` zeroes the chase offset as `clientStopMoving` (kept while a path search is out) |
| Login | the expertise and weight penalties are folded in at load, as `Player.restore` does before `setClient`: the burst's SkillList and EtcStatusUpdate carry them, no post-spawn penalty packets; the burst's `ExUserInfoInvenWeight` sends the real weight limit (it sent 0) |

## Round 32 (2026-12-24)

Audit: `parity-audit-2026-12-24-round32-backlog-tail.md`.

| What | Result |
|---|---|
| Stop-move | a stop during a path search drops the search (Java's search is inline, so `isMoving()` holds): StopMove, offset zeroed, the late reply starts nothing |
| Login | the player is spawned before the EnterWorld burst and restored silently in `Player.restore` order (augments, enchant options, soul crystals, agathions, item skills and runes, dyes, dual-class, abilities, passives, then the weight and expertise penalties); the burst's SkillList and UserInfo carry the grants; no post-burst grant packets |
| Skill list | 4270 (weight penalty) listed at its band, as `refreshOverloaded` adds it to `_skills` |

## Round 33 (2026-12-24)

Audit: `parity-audit-2026-12-24-round33-backlog-tail.md`.

| What | Result |
|---|---|
| Talk stop | one `position::is_moving` (a pending path search counts); talking while moving stops the player, talking to a moving NPC sends the player's StopMove even when standing (`NpcClick.onAction`) |
| Offline traders | restored through `restore_char_data` (`Player.load` → `Player.restore`): item, option, agathion, rune, dye and dual-class skills, abilities and penalties |

## Round 34 (2026-12-24)

Audit: `parity-audit-2026-12-24-round34-backlog-tail.md`.

| What | Result |
|---|---|
| Player idle | `PlayerAI.onIntentionActive` is `setIntention(IDLE)`: one `combat::intent::set_player_idle_intention` (stop follow, drop the intent and cast target, drop a held-back move but keep a queued skill, stop the walk) at the talk stop, the in-reach item click, the chase going idle, the swing refusals (region, dead, peace zone, line of sight), out of arrows, the duel defeat and `Duel.stopFighting` |

## Round 36 (2026-12-25)

Audit: `parity-audit-2026-12-24-round36-backlog-tail.md`.

| What | Result |
|---|---|
| Player idle | every remaining player `setIntention(ACTIVE)` route goes IDLE through `set_player_idle_intention`: target lost or dead (attack, cast, interact, pick-up), the cast geodata check (J, fixed: only for the cast), `onActionForgetObject` (NPC withdraw/relocate, item despawn, logout/teleport, region switches), MOVE_TO arrival, `teleToLocation` (stops the follow), and every `castSkill` refusal with `doCast`'s extra ActionFailed |
| Blocked walk | `onActionArrivedBlocked`: a plain walk stops at the server position; only an attack/interact/pick-up/follow walk lands on the client's point |
| Attack | a non-attack weapon keeps the ATTACK intention, dormant until the next event; an NPC refused for line of sight goes back to its scan |
| Merge | the rooted rush test expects `doCast`'s second ActionFailed; the non-attack weapon test walks into reach before the refusal |

## Round 37 (2026-12-25)

Audit: `parity-audit-2026-12-24-round37-backlog-tail.md`.

| What | Result |
|---|---|
| Casts | `onActionForgetObject` aborts a cast aimed at the forgotten object (literal `canAbortCast`), at despawn, region switch (Java's order) and leave-world; `castSkill`'s checks run on arrival, after the walk; a target dying mid-walk is walked to (a far resurrection now works), the arrival refuses with a bare ActionFailed; an in-range cast runs the geodata check |
| Teleport | queued actions and a held-back equip survive unless a cast is aborted (`NextAction` replay) |
| Merge | the attack think keeps `checkTargetLostOrDead` (a dead attack target still goes IDLE); only the cast think became `checkTargetLost` |

## Round 38 (2026-12-25)

Audit: `parity-audit-2026-12-24-round38-backlog-tail.md`.

| What | Result |
|---|---|
| Cast split | `use_magic_on` is `Player.useMagic` only; `set_cast_intention` is `setIntention(CAST)`; `do_cast`/`cast_skill` is `doCast` → `castSkill` (`checkUseConditions` in Java's order, silent re-resolution, range); the arrival and the NextAction CAST re-entry run only `doCast` (stance variants recast); mute, `isSkillDisabled` and already-casting moved to their Java place; six refusals lose an extra ActionFailed; the intent carries the cast's level and sub-level; J, fixed: `thinkCast` casts at the cast target even with an empty selection |
| Ctrl on monsters | `castSkill`'s "no heal/buff on a monster without ctrl" (INVALID_TARGET) now applies to players; round 11's test had read only the target handler |
| Gone target | a walk in progress runs to its end, then `doCast` fails with ActionFailed and IDLE |
| Merge | the NextAction tests load the real skill table (15484 is not in the test set) |

## Round 39 (2026-12-25)

Audit: `parity-audit-2026-12-24-round39-backlog-tail.md`.

| What | Result |
|---|---|
| Toggles | after the switch-off/group step a toggle goes Java's route: fake death, target handler, `checkCondition`, the queue (held mid-swing/cast), `setIntention` → `doCast` → `castSkill` (MP/HP/mute/weapon/reagent/fame/event); no ActionFailed after a toggle goes on; J, fixed: a toggle ends its cast (good toggle keeps the interrupted intention, offensive or walk-to-cast goes IDLE) |
| Gone target | the walk to a creature follows it (`startFollow` sets the AI target), so its leaving the world ends the cast at once through `onActionForgetObject` |
| NextAction | the recast uses the finished cast's sub-level |
| Events | `isOnEvent` refuses teleport and escape skills (cast and timed item skill) |

## Round 40 (2026-12-25)

Audit: `parity-audit-2026-12-24-round40-backlog-tail.md`.

| What | Result |
|---|---|
| AI target | `AiTarget` mirrors `AbstractAI._target`: set by the attack/interact/follow/pick-up intentions, `startFollow` and `moveToPawn`; cleared on forget, sit, fake death, death, a dead attack target and the cast's `checkTargetLost`; survives IDLE |
| Casts | a toggle's reuse is the raw delay with no time stamp (`triggerCast`); `CastTask` defers a CAST intention set mid-swing to the swing's end; a rooted caster walks to a gone target's last spot (`CastTargetLastSeen`) once free, then `doCast` refuses |

## Round 41 (2026-12-25)

Audits: `parity-audit-2026-12-24-round41-backlog-*` (two slices).

| What | Result |
|---|---|
| AI | the walk to a gone cast target is Java's follow (latch, grid passes, +100 band, 3000 give-up goes IDLE, path replies walked); a leaving player hands every caster aiming at it its last spot; `MoveToIntent` is the MOVE_TO state (click, held-back move, `//move_to`, fear, pull, auto-play); toggles go through `triggerCast` whole |
| Create/inventory/admin/login | `EnableFakePlayers`: fake-player names refused at create and name check; `Item._locData` kept and `RequestSaveInventoryOrder` sets each slot (T1 carries it; Java's container is unordered, so no client check needed); `//quest_info` in Java's registration order (generated table); `.changepassword` behind `AllowChangePassword` with the LS reply; secondary auth (PIN) ported whole, off on the dist |
| Merge | `config_census`' unread-key limit lowered by the two keys that gained readers |

## Round 42 (2026-12-25)

Audits: `parity-audit-2026-12-24-round42-backlog-*` (two slices).

| What | Result |
|---|---|
| Follow | a despawning NPC is forgotten only in its surrounding regions (an out-of-view caster walks to its spot); a FOLLOW given up past 3000 stops the walk; `//editchar` names the real intention; a move click mid-swing keeps the intent and stops the follow, the saved move replays before the think (a killing swing keeps it) |
| Fake players | behind `EnableFakePlayers` (off on the dist): `FakePlayerData`/`FakePlayerChatData`, the player look (`CharInfo`), whisper answers, `//fakechat`, `//reload fakeplayerchat`, refusals by name for block/party/trade/duel/post/vote/friend/clan/couple (denied after 10 s); J, fixed: vote count, two clan-invite throws. AI and combat left |
| Secondary auth | a `CharacterSelect` before the PIN rows load opens the window once they arrive |
| Merge | `config_census` limit lowered by one (`FakePlayerChat`); the fake tests use the admin world for `//fakechat` |

## Round 43 (2026-12-25)

Audits: `parity-audit-2026-12-24-round43-backlog-*` (two slices).

| What | Result |
|---|---|
| Despawn | every holder kind (attack, interact, follow, pick-up, cast) out of the object's surrounding regions keeps it and walks to its last spot; arrival refuses as Java's handlers do (J, fixed: no chat window of a despawned NPC; a running cast at a gone target stops, SM 748 out of range); an attack on a dead NPC still forgets at once |
| Move click | `onIntentionMoveTo`: stunned/asleep/paralysed/skill-blocked saves the move with ActionFailed, rooted changes to MOVE_TO with ActionFailed, no StopMove; the stun end drops the saved move; a despawned walking NPC stands at its last spot (compared, matches) |
| Fake players | behind `EnableFakePlayers` (off on the dist): the nine AI keys, NPC reputation, auto-attack/peace/guard arms, PvP flagging both ways with `PvpFlaggingStopTask`, `RecieveAdventurerBuffs`, AggroFPC sparing, CP and Transfer Pain, kill rewards and the fpcKill reputation, shots, aggressive target pick, running, NpcClick follow, bot report, Wisp; loot and the water re-send left |
| Merge | the round 36 despawn test puts the player in the NPC's region |

## Round 44 (2026-12-25)

Audits: `parity-audit-2026-12-24-round44-backlog-*` (two slices).

| What | Result |
|---|---|
| Despawn/stun | selections released only around the despawn; a spawn-line or GM-spawn respawn keeps its object id (`respawnNpc(oldNpc)`), a leader takes back its live minions; a saved move replays through `onIntentionMoveTo` (dropped at swing end, kept after a cast, waits while action-blocked); a stale `AttackFinish` is dropped after an aborted swing; fear, pull and `//walk` go through `onIntentionMoveTo` |
| NPCs (visible on the dist) | a monster finds a town guard auto-attackable (fights back, its offensive skills hit guards); a dying NPC is set to walking; `callSkill`'s per-target consequences run only for player casters (damage-free NPC skills no longer add hate, wake, faction-call or send defending servitors) |
| Off on the dist | `AnnouncePkPvP` (J, fixed: both lines name the player); `Guard.onAction`'s fake arm; fake-player drops and pickup; the water re-send was already ported (round 24) |
| Merge | the decay test expects the respawn to keep its object id |

## Round 45 (2026-12-25)

Audits: `parity-audit-2026-12-24-round45-backlog-*` (two slices).

| What | Result |
|---|---|
| Respawn/saved move | instance, fortress and siege-guard respawns keep the object id (an instance leader re-adopts its escort); a saved move replays only on the swing's end tick or after a cast, never per tick |
| Guards (off on the dist) | `EnableFactionSystem`/`EnableFactionGuards` read, `characters.faction` restored; a guard is auto-attackable for and hostile to the other side; `Guard.onAction` attacks an enemy guard on the first click |
| Skill see (visible on the dist) | the scan gates on a player behind the caster (summons, decoys, totems, traps, Incarnations), centred on the player; support hate to the summon or the player; scripts hear summon and totem casts as the player; the raid curse hits the player behind the cast |
| `AltMobAgroInPeaceZone` | compared: unreachable (no `NoPvPZone` in the datapack) |
| Merge | the backlog's two sides each kept the other's finished lines; dropped |

## Round 46 (2026-12-25)

Audits: `parity-audit-2026-12-24-round46-backlog-*` (two slices).

| What | Result |
|---|---|
| Swing/summon (visible on the dist) | an aborted swing no longer replays a saved move (`AttackState::finish_cancelled`); Orfen pulls a casting servitor or pet onto herself and paralyses it (1 in 5); town guards notice a PK's summon within 500 |
| NoPvPZone | loads as `ZoneKind::NoPvp` (no zone file uses it); peace, PvP, compass and duel checks; the `pvp.rs` legs are left |
| Faction system (off on the dist) | all 15 `FactionSystem.ini` keys; other-side auto-attack, no flag, karma only for own-side kills; base respawn; chat scramble and side filters, whisper refusal; Unstuck refusal; EnterWorld colours and banner; character-select balance; manager script (npc 500); `characters.faction` written back. J, fixed: live online counts, not Java's stale side maps |
| Merge | the ladder-title test gets a rung (the test config ships none) |
| Backlog | four older faction lines (rounds 2, 11, 12, 13) resolved and dropped |

## Round 47 (2026-12-25)

Audit: `parity-audit-2026-12-24-round47-backlog-tail.md`.

| What | Result |
|---|---|
| NO_PVP | `in_peace` reads NoPvPZone; `isInsideZone(PVP)` is `PVP && !PEACE && !NO_PVP` for the active-siege half too (the peace leg was missing — visible where a peace zone overlaps a running siege); enter/exit `broadcastInfo` |
| Starting location (off on the dist) | `StartingLocation.ini` read; custom point, then faction start, then template |
| Attackable AI (visible on the dist) | "Do not leave dead player": a mob or minion whose target lies dead stays put (no random walk, idle buff or leader follow); `ATTACKABLES_CAMP_PLAYER_CORPSES` gates the walk home |
| Guards (off on the dist) | `GuardAttackAggroMob`: the Monster arm and the guard's mob scan |
| Fake players | a monster ignores a fake player in a peace + NO_PVP zone with `AltMobAgroInPeaceZone` off |
| Already resolved | whisper, FakePlayerInfo (round 42), NpcClick follow, Monster fake arm (round 43), AttackableAI fake branches (rounds 43–44), NOPVPZONE compass (round 46): lines dropped |

## Round 48 (2026-12-25)

Audit: `parity-audit-2026-12-24-round48-backlog-ai.md`.

| What | Result |
|---|---|
| `Attackable.setTarget(null)` | one `hate::clear_target` (aggro entry removed, −25 calm on an empty list, AI ACTIVE), wired at forget-object (view loss, NPC despawn/decay/teleport), teleport, region off, targetable off (`//settargetable` too), fake-death untarget, Untargetable/DisableTargeting/Passive/Distrust/TargetCancel; idle buffs set the target |
| Walk home (visible on the dist) | a drifted mob holding a live, visible target stays; the random walk heads for the spawn outside the radius |
| `Npc.isAutoAttackable` for an Attackable asker (visible on the dist) | targetable, `!isInMyClan`, `hating > 0`; Monster's arms only for a monster target; `guard_mob_scan` uses it |
| Forget (visible on the dist) | a mob forgets a departing player only when it is the AI target |
| Merge | clean; six existing tests moved to `NpcAi.target` by the agent |

## Round 49 (2026-12-25)

Audit: `parity-audit-2026-12-24-round49-backlog-ai.md`.

| What | Result |
|---|---|
| Forget-object cast abort | `canAbortCast` (the caster's own target is null) aborts an NPC cast aimed at the leaver before `setTarget(null)`, also on the NPC's own block change |
| Minion idle buffs | `follow_leader` tries every buff (Java's loop has no `return`) |
| `Npc.isAutoAttackable` summon leg (visible on the dist) | a servitor or pet attacks any NPC reaching `Npc.isAutoAttackable` (guards, folk, merchants, gatekeepers) without Ctrl; NOT_FRIEND area skills take them; classes with their own override excluded. Checked by the main agent against Java ("Summons can attack NPCs.") |
| `getHating` write-back | `is_auto_attackable`'s hate read strikes hidden/gone and stops dead entries (settled after each think and at the tick boundary) |
| Merge | clean |

## Round 50 (2026-12-25)

Audit: `parity-audit-2026-12-24-round50-backlog-ai.md` (every `instance/*.java` override of `isAutoAttackable`/`canBeAttacked`/`isAttackable` tabled).

| What | Result |
|---|---|
| VillageMaster (visible) | open to a monster attacker (`OPEN_TO_A_MONSTER`) |
| UCTower (visible) | `isAutoAttackable`/`canBeAttacked` true; the team test moved to `reduceCurrentHp` (`tower_refuses_hit`) |
| SiegeFlag (visible) | `!isInvul()` first, for any attacker |
| Tower/Artefact/Defender/FortCommander (visible) | answer on their own, up front, without the hate leg; `Tower.canBeAttacked` true during its siege |
| FriendlyMob, `Npc.isAutoAttackable` (visible) | a PK finds a FriendlyMob open; `!isTargetable()` closes for every attacker |
| FriendlyNpc | J, kept: Java's `isAttackable()` test would close every monster; the port follows Java's comment |
| Merge | clean |

## Round 51 (2026-12-25)

Audit: `parity-audit-2026-12-24-round51-backlog-ai.md` (every `instance/*.java` `reduceCurrentHp` override compared).

| What | Result |
|---|---|
| `UCTower.reduceCurrentHp` (visible) | whole body: team gate, raw HP cut with a status update only on an int change, else `doDie`; no events, hate, HP block, message |
| `Door.isAutoAttackable` (script door) | true at once; the door hit timer drops a hit on a dead door (siege gates too) |
| Artefact | both overloads empty: no damage |
| Door (visible) | a wall's refused hit sends no damage message; HP-block and GM `canGiveDamage` gate the HP cut |
| SiegeFlag | J, kept: Java's warning sits on the 3-argument overload no fight calls; the port warns on every hit, now after the damage message, and on script hits |
| Merge | clean |

## Round 52 (2026-12-25)

Audit: `parity-audit-2026-12-24-round52-backlog-ai.md`.

| What | Result |
|---|---|
| Script `reduceCurrentHp(amount, attacker, null)` (visible) | runs the 3-argument path: attacker damage message (Olympiad tally), Summon/Doppelganger received-damage line, siege-flag warning once |
| Script skill context | `quest_attack_skill` cleared for the call (Java passes `null`); fixes Faeron's recursive Ratel halving |
| Pailaka keg | `npc_reduce_current_hp_by_skill` passes skill 5714 |
| `//kill` | 3-argument call, overload set |
| Merge | clean |

## Round 53 (2026-12-25)

Audit: `parity-audit-2026-12-24-round53-backlog-ai.md`.

| What | Result |
|---|---|
| Script blows (visible) | Q10709 (a 1-point blow each way), Q10791 (Kain takes the captain's blow; engages after FriendlyNpcAI's −10 global aggro runs down), Freya stage 4 support (two 1-point blows per friend), Istina `REWARD_DAMAGE` (summed dealer damage as the finishing blow; F229's fallback kept) now call `reduceCurrentHp` as Java does |
| Q753 | the vaccine checks the caster's current target |
| `//kill` | clears and restores an NPC's `AdminFlags.invul` around the blow (J, fixed: Java's `isInvul()` test made teleporting/spawn-protected targets invulnerable for good) |
| `//kill_menu` | Java's `AdminMenu.handleKill`: no effect strip, no invul clear |
| Kept | YeSagiraGuards (F254) |
| Merge | the Kain test advances the whole world tick (`advance_ticks` runs only due tasks, not the AI) |

