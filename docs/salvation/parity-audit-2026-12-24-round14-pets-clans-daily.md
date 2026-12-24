# Parity audit 14: pets, clans, social, daily reset (core-managers-data batch 4)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/`: `data/holders/{PetData,PetLevelData,ClanMasteryHolder,ClanShopProductHolder}.java`, `data/xml/{PetDataTable,PetSkillData,ClanLevelData,ClanMasteryData,ClanShopData,ClanHallData,ResidenceFunctionsData,DailyMissionData}.java`, `data/sql/{PetNameTable,CharInfoTable,CrestTable,PartyMatchingHistoryTable}.java`, `managers/{ClanEntryManager,MentorManager,MatchingRoomManager,DuelManager,DailyResetManager}.java`, with the callers they lean on (`Player.broadcastStatusUpdate`'s duel line, `ConfirmMenteeAdd.validate`, `Mentee`, `ClanHall`'s constructor, `ResidenceFunctionTemplate`, `DailyMissionDataHolder`, the recruit-board and draft-list search packets). Port = `crates/gameserver/src`: `data/{pet_data,pet_skill_data,clan_level_data,clan_mastery_data,clan_shop_data,clan_hall_data,residence_function_data,daily_mission_data}.rs`, `game_loop/servitor/pet_name.rs`, `db/commands/social.rs`, `world.rs` + `game_loop/mail/store.rs` (the CharInfoTable maps), `game_loop/clans/{crests,recruit}.rs`, `model/mentoring.rs` + `game_loop/social/mentoring.rs`, `model/matching_room.rs` + `game_loop/party/rooms.rs`, `game_loop/combat/duel.rs`, `game_loop/upkeep/daily_tasks.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" with the reason.

Line numbers on the port side are from before this pass. The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round14_pets_clans_daily_tests.rs`, plus `a_reset_missed_while_down_is_caught_up` in `upkeep/daily_tasks.rs`.

Runtime pet behaviour (`Pet`, `Summon`, `PetManager`) is model batch 13's and the clan administration packets network batch 7's; this pass read only the loaders, tables and managers.

## 1. PetDataTable, PetData, PetLevelData

Java `PetDataTable.parseDocument`, `PetData`, `PetLevelData` vs `data/pet_data.rs`.

1. **V: every pet's top exp rows read 0.** `PetLevelData` takes `(long) set.getDouble("exp")`; 52 of the 56 species files carry a fraction on their top row (`35216482660.8` on the Wolf), and the Twilight hatchling and striders on 24–42 rows. The port parsed `exp` as an integer, so those rows were 0: the level band scan (`servitor/exp.rs`) and the exp cap read a 0 threshold at the top of the table. **F** parsed as a double and truncated. Test `pet_exp_rows_with_a_fraction_load`.
2. **M: `hungry_limit` and `load` defaults.** `PetData` starts at `_hungryLimit = 1`, `_load = 20000`; 31 species set no `hungry_limit` (2 no `load`). The port defaulted both to 0, so those pets were never hungry (Java: below 1% of the bar). **F** Java's defaults. Test `pet_defaults_follow_java`. (`load` has no reader in Java either.)
3. **M: the per-level bases are Java `float`s.** `getFloat("org_hp")` etc. are widened to double in the finalizers, so a pet's base carries the float's rounding (`0.9` → `0.899999976`). The port kept the full double. **F** `java_float` parses through `f32`. `real_dist_pets_load`'s regen assertion now expects the float.
4. **M: `speed_on_ride`'s `slowFly`/`fastFly`.** Left: parsed by Java but nothing reads `FLY_*_SPEED` from a pet row (round 2 noted the same).
5. Compared and matching: the item → pet lookup (no two species share a collar on this dist, so Java's first-match scan and the port's map agree), `getPetLevelData`'s clamp to the top row and null below the floor, `getMinLevel`/`getMaxLevel`, `sync_level`, the `food` set and its `HashSet` order, `<skills>` rows and `getAvailableLevel` (both shapes and the `found` tail).

## 2. PetSkillData

Java `PetSkillData` vs `data/pet_skill_data.rs`, `servitor/ai.rs::use_servitor_skill`.

1. **M: rows naming a skill that does not exist.** Java skips a row whose skill (at `max(level,1)`) is not in `SkillData`; the port keeps it and finds no skill at cast time, so the order fails silently either way. Left: the two differ only if a servitor had both a missing and a present level of one skill, which needs a load-time `SkillData` pass the loader does not have.
2. Compared and matching: `getAvailableLevel` (level-0 rows scale `lvl/10`, then `7 + (lvl-70)/5`, clamped to the skill's max; fixed rows take the highest), the 0 for an unknown servitor or skill. `getKnownSkills`/`getKnownSkill` serve only AutoPlay and the auto-use manager (core-ai batch 4).

## 3. PetNameTable

Java `PetNameTable` vs `servitor/pet_name.rs`, `db/commands/social.rs::check_pet_name`.

1. **M: the name-taken check was case-sensitive.** Java's `pets` table is `utf8_unicode_ci`, so `p.name=?` matches "Rex" against "rex". The port compared exactly. **F** `lower()` on both sides, as the character-name check already does. (DB query; no unit test.)
2. **M: `isAlphaNumeric`.** Java `Character.isLetterOrDigit` (letters, decimal digits); the port's `char::is_alphanumeric` also accepts other numeric classes (`²`, Roman numerals). Left: `PetNameTemplate` (letters and digits by default) refuses them next, so only a widened template shows it.
3. Compared and matching: the collar item id from the template, the JOIN on the collar's item id, `isValidPetName`'s full-match regex and the broken-pattern fallback.

## 4. CharInfoTable

Java `CharInfoTable` vs `world.rs` (`char_ids_by_name`, `char_names_by_id`, `char_access_levels`), `mail/store.rs`, `character/rename.rs`, `db/queries/character_load.rs`, `model/components/social.rs::FriendMemos`.

1. Compared and matching: the boot load of id/name/access level, `getIdByName`'s case-insensitive lookup, `getNameById`, `addName` on a rename (the old name freed), `removeName` on delete, `getAccessLevelById` for offline characters, `doesCharNameExist` (case-insensitive like the `characters` collation), the memo filter (`action`+`bypass`, tag strip; F124 kept), and the on-demand level/class/clan/creation/last-access columns (`DbCommand::LoadCharDetail`).
2. The admin un-ban path resolving offline characters by id only (`admin/moderation.rs`) is AdminData's, batch 6.

## 5. CrestTable

Java `CrestTable.load/createCrest/removeCrest` vs `game_loop/clans/crests.rs`, `net/db_events.rs`.

1. **M: unused crests were never deleted.** `load` deletes every stored crest no clan uses, except the newest id (never reused, so a client cache cannot show a stale image). The port kept them all. **F** `crests::load_crests`.
2. **M: a row of an unknown type loaded.** Java warns and skips it. **F** same.
3. **M: a clan pointing at a missing crest kept the id.** Java clears it (`changeClanCrest(0)`, `changeLargeCrest(0)`, `changeAllyCrest(0, true)`) and saves the row. The port left the id, so the client asked for a crest that does not exist. **F** cleared and written (`UpdateClanCrest`/`UpdateClanCrestLarge`/`UpdateClanAllyCrestSelf`). Test `boot_drops_unused_crests_and_clears_missing_ones`.
4. Compared and matching: `_nextId` one past the highest stored id, `createCrest`, `removeCrest`'s guard on the newest id.

## 6. ClanEntryManager

Java `ClanEntryManager` vs `game_loop/clans/recruit.rs`, `db/queries/clans.rs`.

1. **M: orphan recruit rows stayed in the DB.** `load` sends an entry whose clan is gone through `removeFromClanList`, which deletes the row. The port dropped it from memory only, so it was filtered again at every boot. **F** `recruit::load_recruit_clans` deletes it. Test `boot_deletes_recruit_rows_of_missing_clans`.
2. Compared and matching: the application, waiting-list and clan-list add/update/remove with their 5-minute locks (only the waiting-list and clan-list removals arm one), `getPlayerLockTime`/`getClanLockTime`'s truncated minutes, `getClanIdForPlayerApplication`, the sorted waiting list (level filter, the four comparators, role unhandled as in Java), the clan list's level/karma filter and comparators, the by-name searches (both sides lower-cased by the packets).

## 7. ClanLevelData, ClanMasteryData, ClanMasteryHolder, ClanShopData, ClanShopProductHolder

Compared and matching: the 16-row level table (exp, common/elite caps, max level 15), the mastery nodes with skill1 mandatory and a missing skill dropping the node, the prerequisite pair, the 13 shop products in file order with an unknown item dropped and `getProduct`'s first match.

## 8. ClanHallData, ResidenceFunctionsData

Java `ClanHallData`, `ClanHall`'s constructor, `ResidenceFunctionsData`, `ResidenceFunctionTemplate` vs `data/clan_hall_data.rs`, `model/clan_hall.rs`, `data/residence_function_data.rs`.

1. **M: defaults for a hall with no name or type.** Java: name `"None"`, type `OTHER`. The port: empty name, and any unknown type read as `AUCTIONABLE` (up for auction). **F** Java's defaults (all 57 shipped halls set both). Test `a_clan_hall_without_a_type_is_other`.
2. **M: a `<door>` id DoorData does not know is dropped by Java.** Left: the port keeps the id; it only matters to `getClanHallByDoorId`, and the loader has no DoorData.
3. **M: `<teleportList>` is not parsed.** Left: Java parses it into `ClanHall._teleports`, but nothing reads it — the manager's teleport function uses the teleporter lists, as the port does.
4. Compared and matching: auction `minBid`/`lease`/`deposit`, the NPC list, owner restart and banish points; the function catalogue (8 types, 26 levels, `Ndays` durations, the outer attributes merged into each level).

## 9. MentorManager

Java `MentorManager`, `Mentee`, `ConfirmMenteeAdd.validate` vs `model/mentoring.rs`, `game_loop/social/mentoring.rs`.

1. **M: mentee order.** Java's `getMentees` iterates a `ConcurrentHashMap` (id order for these keys); the port keeps bond order, which `ExMentorList` shows. Left: cosmetic.
2. Compared and matching: the boot load, `addMentor`/`removeMentor` (a mentor with none left is no longer one), `isMentor`/`isMentee`/`getMentor`, `deleteMentor`'s row, the penalty variable (`Mentor-Penalty-<id>`, F108 kept), `isAllMenteesOffline`/`hasOnlineMentees` with `isOnlineInt` (offline traders count as online), `cancelAllMentoringBuffs`, and `validate`'s checks in Java's order (not online, not awakened, penalty with its d/h/m split, self, level 86+, subclass, three mentees, already mentored). The Mentee's name and class are read live where Java keeps a copy from load; the port's is the current one.

## 10. MatchingRoomManager, PartyMatchingHistoryTable

Java `MatchingRoomManager`, `PartyMatchingHistoryTable` vs `model/matching_room.rs`, `game_loop/party/rooms.rs`, `db/queries/social.rs`, `db/commands/social.rs`.

1. Compared and matching: the shared room id counter from 1, the waiting list as a set, its level/class/name filter (both sides lower-cased, Java lower-cases only the name: kept), the CC room filter (exact location, band contains the level), the history's 100-row cap with the write-through insert.
2. Kept from earlier passes: `MY_LEVEL_RANGE`'s inverted band test (J, fixed), the solo-room removal (J, fixed), F125's history order. `getPartyMathchingRoom(location, level)` takes an exact location in Java; the port's quick join also treats a negative location as any, as the room list does.

## 11. DuelManager

Java `DuelManager`, `Player.broadcastStatusUpdate`'s duel line vs `game_loop/combat/duel.rs`, `game_loop/party/mod.rs`.

1. **V: the duel panel never updated.** `broadcastStatusUpdate` sends `ExDuelUpdateUserInfo(this)` to the opposite team (`broadcastToOppositTeam`: the opponent of a 1v1, every member of the other party) whenever a live duellist's CP or HP changes. The port sent it once, at the start, so each side watched the other's bars frozen at the opening. **F** `duel::broadcast_status_to_opposite_team`, from `party::notify_party_vitals` (the port's `broadcastStatusUpdate` hook), only once the countdown is over (`isInDuel`). Test `a_duellists_bars_reach_the_opponent`.
2. **M: Java sends it on a CP or HP change, not an MP-only one.** Left: the port's status hook does not tell which bar moved (the same gap as the party window's, backlog "needCp/Hp/MpUpdate"); an MP-only change sends one extra packet with the same bars.
3. Compared and matching: `addDuel`'s PvP-flag cancel (every member for a party duel, both duellists otherwise, the message to all), `doSurrender`, `onPlayerDefeat`, `onRemoveFromParty`'s callers, `getDuelArena`'s four arenas. `onBuff` has no caller in Java. The `Duel` lifecycle itself (`actor/holders/player/Duel.java`) is a core-model unit, not compared here.

## 12. DailyResetManager

Java `DailyResetManager` vs `game_loop/upkeep/daily_tasks.rs` and the sub-resets it calls.

1. **V: a reset missed while the server was down never ran.** The constructor runs `onReset()` at boot when today's 06:30 has passed and the `DAILY_TASK_RESET` stamp is not later than it. The port only scheduled the next 06:30, so a server down over 06:30 skipped that day's vitality, recommends, world chat, leader transfers and the rest. **F** `daily_tasks::catch_up_at_boot`, run from the last boot event (`FortsLoaded`, after the global variables and clans, before the login link opens). Test `a_reset_missed_while_down_is_caught_up` (the rule; the boot call reads the wall clock).
2. **V: the Olympiad was saved only at shutdown.** `onSave` runs every 30 minutes: `GlobalVariablesManager.storeMe()` and, during the competition period, `saveOlympiadStatus()`. The port had no such beat, so a crash lost every noble point since boot. **F** `ScheduledTask::DailyResetSave` (armed with the daily reset, re-arms itself) saves the Olympiad in its period; the global variables are already written through. Test `the_half_hour_save_stores_the_olympiad_in_its_period`.
3. **M: the clock is UTC.** Left: already on the backlog ("Daily/weekly resets … run in UTC"); the hosts run in UTC.
4. **M: the prime shop and attendance resets.** Left: both systems are off by config on this dist (coverage n/a).
5. Compared and matching: the Wednesday branch (leader transfers with the nominee still a member, full vitality, clan contribution, clan mission count) and the daily vitality add on other days with Java's DB `IF(=max, keep, +max/4)` (F90 kept), the 1st-of-month Ceremony of Chaos reset, `resetDailySkills` (2510, 22180; level 1's reuse key), `resetDailyItems` (47387, with an item list for whoever held one), world chat (gated on `WorldChatEnabled`), recommends (`-20`, `rec_left 0`), the training camp, the stamp written first, `OnDailyReset` last.

## 13. DailyMissionData

Java `DailyMissionData`, `DailyMissionDataHolder`'s constructor and `isDisplayable` vs `data/daily_mission_data.rs`.

1. Compared and matching: rewards filed by id in order of first appearance and flattened, the attribute defaults (`dailyReset`, `isOneTime`, `isMainClassOnly` true; `isDualClassOnly` false; `isDisplayedWhenNotAvailable` true), items, class restrictions, the handler name with its params (an unregistered name loads as no handler), `isAvailable`. The handlers' F-fixes (F14, F15, F117–F119) are kept.

## Left

- **M** PetSkillData: a row whose skill is missing from SkillData is kept (Java skips it at load); differs only with mixed missing/present levels of one skill — §2.1
- **M** PetNameTable: `char::is_alphanumeric` accepts non-decimal numerics Java's `isLetterOrDigit` refuses; the name template refuses them next — §3.2
- **M** Pet `speed_on_ride` `slowFly`/`fastFly` not parsed; no reader — §1.4
- **M** ClanHallData: a `<door>` id unknown to DoorData is kept (Java drops it) — §8.2
- **M** ClanHallData: `<teleportList>` not parsed; no reader in Java — §8.3
- **M** MentorManager: mentees listed in bond order, Java in map (id) order — §9.1
- **M** DuelManager: `ExDuelUpdateUserInfo` also goes out on an MP-only change (Java: CP or HP) — §11.2
- **M** DailyResetManager: UTC clock — already on the backlog — §12.3
