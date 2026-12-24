# Parity audit 16: admin, moderation, services, infrastructure (managers/data batch 6)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/`: `data/xml/{AdminData,ActionData}.java`, `data/sql/AnnouncementsTable.java`, `data/{BotReportTable,SchemeBufferTable}.java`, `model/{AccessLevel,AccessRight}.java`, `model/actor/holders/player/ActionDataHolder.java`, `model/holders/{PunishmentHolder,SellBuffHolder}.java`, `managers/{PetitionManager,PunishmentManager,SellBuffsManager,PremiumManager,CustomMailManager,GlobalVariablesManager,ServerRestartManager,ZoneBuildManager,AntiFeedManager}.java`, `data/sql/OfflineTraderTable.java`, `managers/IdManager.java` and `util/DatabaseIdManager.java` (the id walk and `cleanDatabase`/`cleanTimestamps`), with the callers they lean on (`EnterWorld`, `RequestPetition`, `SkillCaster.startCasting`'s `MagicSkillUse`, `BotReport`'s player action). Port = `crates/gameserver/src`: `data/{admin_data,action_data,scheme_buffer}.rs`, `game_loop/moderation/{bot_report,petition,punishment}.rs`, `model/{punishment,petition}.rs`, `game_loop/commerce/{sell_buffs,offline_trade}.rs`, `game_loop/admin/{premium,zone_build,mod}.rs`, `game_loop/mail/custom.rs`, `game_loop/upkeep/{announcements,global_vars,restart}.rs`, `db/{boot,queries/world,commands/mod}.rs`, `config/dualbox.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise the reason it was left.

The pass was built and passed clippy and `cargo dupes check`; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round16_admin_services_tests.rs`.

On this dist: `EnableBotReportButton = True`, `SellBuffEnable = True`, offline trade on; `PremiumSystemEnabled`, `CustomMailManagerEnabled`, `ServerRestartScheduleEnabled`, `AntiFeedEnable` off; every dualbox cap 0.

## 0. AdminData, AccessLevel, AccessRight, ActionData, ActionDataHolder

Java `AdminData`, `AccessLevel`, `AccessRight`, `ActionData`, `ActionDataHolder` vs `data/admin_data.rs`, `data/action_data.rs`, `game_loop/admin/mod.rs`, `game_loop/npc/cast.rs`.

1. **M: a summon's cast never named its action button.** `SkillCaster.startCasting` writes `MagicSkillUse(…, caster.isSummon() ? ActionData.getSkillActionId(skill.getId()) : -1)`; the action id ends the packet as `actionId >= 0 ? 1 : 0` then the id, so the owner's client greys the button that cast it for the reuse. The port wrote `0, 0` always and did not keep the `PetSkillUse`/`ServitorSkillUse` reverse map. **F** `ActionData::skill_action_id` (built at load from those rows), `server_packets::magic_skill_use_with_action`, used by `npc::cast::start_cast` for a servitor or pet. Tests `magic_skill_use_writes_the_summon_action_id`, `action_data_maps_a_summon_skill_back_to_its_action`.
2. **M: a doc comment said a command's default level was 7.** Java and the port read `getInt("accessLevel", 100)`. **F** the comment.
3. **M: `AdminData.getAccessLevel` makes a User-shaped level for an undefined id**, and an access level's `childAccess` naming an undefined one does the same. Left: every id the dist names (−1, 0, 10…70, 100) is defined.
4. Compared and matching: the `AccessLevels.xml` attributes and their defaults, `hasChildAccess`, `isGm` (the level's `isGm` flag), `AdminCommands.xml` `confirmDlg` and level, the GM list (`addGm`/`deleteGm`, `GMStartupAutoList = False` registering every GM hidden, `RequestGmList`), `ActionData`'s handler/option rows.

## 1. BotReportTable

Java `BotReportTable.reportBot`, `ResetPointTask`, `punishBot` vs `game_loop/moderation/bot_report.rs`.

1. **M: zone gate read the zone table, not the target's zones.** Java refuses a target `isInsideZone(PEACE) || isInsideZone(PVP)`; `PVP` includes an active siege zone (`SiegeZone.onEnter`). The port asked for a raw `Peace`/`Pvp` zone at the point, so a target in a running siege could be reported. **F** peace/arena by zone, plus `pvp::active_siege_residence`.
2. **M: a registered Olympiad player could not be reported.** Java tests `isInOlympiadMode()` only; the port also refused anyone in the registration queue. **F**. Test `an_olympiad_registrant_can_be_reported`.
3. **J: "has not acquired any XP after connecting" compared against 0.** Java has `PlayerStat.setStartingExp` and the check `getExp() == getStartingExp()` but no caller of the setter, so `_startingXp` is always 0. **F** (J, fixed) `bot_report::on_enter_world` records `StartingExp` at `EnterWorld` with the feature on; the check compares against it (0 without one, Java's default). Removes backlog "PlayerStat.setStartingExp". Test `a_target_without_exp_since_entering_cannot_be_reported`.
4. **J: the cooldown message printed the minutes since the last report.** "You can make another report in $s1 min." gets `reuse / 60000`. **F** (J, fixed) `(delay − reuse) / 60000`. Test `the_report_cooldown_names_the_minutes_left`.
5. **M: a punishment row's system message id 0 was dropped.** Java sends it when `> -1`. **F** `>= 0`.
6. Compared and matching: the report, reporter and IP-registry checks and their order, the same-clan rule, points and the reset task, the load from `bot_reported_char_data` (the reset-hour walk-back), the punishment ladder (exact and range rows), the chat ban, `BOT_REPORT_ACTION_ID`.

## 2. PetitionManager

Java `PetitionManager`, `Petition`, `RequestPetition` vs `game_loop/moderation/petition.rs`, `model/petition.rs`.

1. **M: a hidden GM opened the petition desk.** `RequestPetition` asks `AdminData.isGmOnline(false)`, which skips GMs hidden from the GM list (every GM, with `GMStartupAutoList = False`). The port counted any GM. **F** a visible GM is needed. Test `a_hidden_gm_does_not_open_the_petition_desk`.
2. **M: an over-long petition vanished.** Over 255 characters Java answers SM 971 "The petition can contain up to 800 characters." **F** (`sm_ids::THE_PETITION_CAN_CONTAIN_UP_TO_800_CHARACTERS`, checked against Java's id; the length counts UTF-16 units as Java's `String.length`). Test `an_overlong_petition_is_answered`.
3. **M: the GMs' "Petition System" lines carried no speaker.** Java builds the `CreatureSay` with the petitioner as the speaker object. **F**.
4. **M: the GM pages were the port's own.** `viewPetition` fills `data/html/admin/petition.htm` (`%petition%`, `%time%` as `yyyy-MM-dd HH:mm`, `%type%`, `%petitioner%`, `%online%`, `%text%`); `sendPendingPetitionList` builds Java's table (Main/Back, Reset/Refresh, alternating `131210`/`444444` rows, online colours, View/Reject or the responder, more than ten rows ends in "There is more pending petition..."). **F** both.
5. **J: the pending list writes the petition type a second time outside any cell** (`"</td>" + getTypeAsString() + "<td …>"`). **F** (J, fixed) shown once, in its cell.
6. **M: a line to a responder who is gone.** `sendActivePetitionMessage` → `sendResponderPacket`: a responder no longer online ends the consultation `RESPONDER_MISSING`. The port sent the line to both and carried on. **F**.
7. **M: petition ids come from a private counter**, Java's from `IdManager`. Left: they are never persisted and never meet another id.
8. Compared and matching: accept/reject/cancel/end flows and their messages, feedback and its table row, the "one pending petition" and "already in consultation" gates, `PetitioningAllowed`/`MaxPetitionsPerPlayer`/`MaxPetitionsPending`, the logout handling, the petition chat channels.

## 3. PunishmentManager, PunishmentHolder

Java `PunishmentManager.startPunishment`/`stopPunishment`/`load`, `PunishmentHolder` vs `model/punishment.rs`, `game_loop/moderation/punishment.rs`.

1. **V: a ban did not touch access levels.** Java's BAN start sends the account's level −1 to the login server (ACCOUNT) or writes `characters.accessLevel = -1` (CHARACTER), and the stop (by GM or expiry) sets 0. The port only kicked. **F** `set_ban_access_level`, from start, stop and expiry: `LoginLinkCommand::SetAccountAccessLevel` or `DbCommand::SetAccessLevel` plus the in-memory level and `char_access_levels`. Test `a_ban_sets_and_lifts_the_access_level`.
2. **J: Java's character ban is overwritten by the ban's own kick.** The kicked online character is stored with the access level it held in memory, over the −1. **F** (J, fixed) the in-memory level follows the column.
3. **M: two punishments of one type stood side by side; an expired one was registered.** `PunishmentHolder` is a map per (key, affect) by type, and `addPunishment` ignores an expired task. The port's list kept duplicates (one `remove` left the player punished) and registered any row. **F** `PunishmentManager::add(task, now)`. Test `the_punishment_holder_keeps_one_per_type_and_skips_expired`.
4. Compared and matching: the load (expired rows skipped and counted), the expiry task armed per punishment, `hasPunishment` by the four affects, the jail/chat-ban/party-ban effects (round 2 for the chat gate).

## 4. SchemeBufferTable

Java `SchemeBufferTable.load` vs `data/scheme_buffer.rs`.

1. **M: the available-buff table took the last listing, and rows without a price.** Java reads a `<buff>` only with `id`, `level` and `price`, and keeps the highest level a skill is listed at across categories. **F**. Test `the_scheme_buffer_table_keeps_the_highest_priced_level`.
2. **M: the `SchemeBuffer` NPC instance's bypasses** (the scheme editor pages, prices, categories). Left: custom NPC 50008, not spawned on the dist; the community board's scheme execute uses only the level table.
3. Compared and matching: the player scheme rows (`buffer_schemes` load/save, the per-scheme skill filter against the table).

## 5. SellBuffsManager, SellBuffHolder

Java `SellBuffsManager` vs `game_loop/commerce/sell_buffs.rs`.

1. **V: the three community-board menus were the port's own rows.** `buildBuffMenu` (seller MP gauge 250 wide, header buttons, icon/name with `+N` past level 100/level/MP cost `mpConsume × multiplier`/price with the payment item's name/Buy Buff, empty rows to ten, Previous/Next page buttons), `buildEditMenu` (old price, `$price_<id>` box, Edit and X buttons, "You don't have added any buffs yet!"), `buildSkillMenu` (price box and Add Buff, "At this moment you cannot add any buffs!", pager). **F** all three as Java writes them. Removes backlog "SellBuffsManager community-board menus".
2. **M: a buy checked the listing before the seller's MP.** Java answers "… has no enough mana for …!" before it looks the holder up. **F** reordered. Removes backlog "sellbuffbuyskill holder lookup before the seller MP check".
3. **M: the shop title.** Java appends every word followed by a space to "BUFF SELL: ", and the 40-character limit counts that trailing space. **F**.
4. **J: `canStartSellBuffs` has no caller in Java**, so a dead, jailed, mounted or transformed character could open a shop. The port already ran the gate; its comment said otherwise. **F** (J, fixed; comment).
5. Compared and matching: the start/stop flow and its title, the price bounds and messages, `MaxBuffs`, the whitelist (`SellBuffData.xml`), the payment and the seller-cast buff, the range check.

## 6. OfflineTraderTable

Java `OfflineTraderTable.storeOffliners`/`restoreOfflineTraders`/`onTransaction`, `OfflineTradeUtil.offlineMode` vs `game_loop/commerce/offline_trade.rs`.

1. **V: an offline buff shop was lost at restart.** Java stores a player selling buffs as type `SELL_BUFFS` (9) with one row per buff (`skill id, 0, price`), and restores it as a `PACKAGE_SELL` store with `setSellingBuffs(true)` and the buff list. The port stored it as an empty package shop. **F** both halves. Migration: none; `character_offline_trade.type` is an `INTEGER` and the rows keep their shape. Rollback risk: a binary from before this change reading a type-9 row spawns the character with store byte 9 and no store, outside the offline-trader table (it stands until the next restart rewrites the rows); clear `character_offline_trade` rows with `type = 9` before rolling back.
2. **V: a restored shop stood.** `restoreOfflineTraders` calls `player.sitDown()`. **F** `sit_stand::sit_down` after the restore.
3. **M: a restored shop had no offline marker.** The restore applies one random `OfflineAbnormalEffect` too, as entering offline mode does. **F** the shared `add_offline_abnormal_effect`.
4. **M: a registered Olympiad player could not go offline.** `offlineMode` tests `isInOlympiadMode()`; the port also refused the queue. **F**.
5. Compared and matching: the store/restore SQL and its realtime mode, `OfflineMaxDays`, the name colour, `OfflineDisconnectFinished`, the package/sell/buy/manufacture lines, the login-server kick of a restored account.

## 7. PremiumManager

Java `PremiumManager` vs `game_loop/admin/premium.rs`.

1. **M: an expired premium row lived on.** The login listener calls `removePremiumStatus(account, false)` when the expiry has passed. **F** the row is dropped (`DbCommand::DeletePremium`) at `EnterWorld`.
2. **M: premium ended only at the next login.** Java arms `PremiumExpireTask` at login and on `addPremiumTime` for the online character; it sends `ExBrPremiumState(false)`. **F** `ScheduledTask::PremiumExpire { object_id, end }` (a task whose end no longer matches the account does nothing, so re-arming needs no cancel).
3. Compared and matching: `addPremiumTime`'s base (now or the current end), `ExBrPremiumState`, the `//premium` panel.

## 8. CustomMailManager

Java `CustomMailManager` vs `game_loop/mail/custom.rs`.

1. **M: an offline shop did not get its mail.** `World.getPlayer(id)` with `isOnline()`: an offline trader is in the world and online in Java. **F** delivered to offline traders too.
2. **M: a non-stackable count made one item.** `Mail.addItem` → `ItemContainer.addItem` creates one instance per unit of a non-stackable (with `MultipleItemDrop`), and skips an unknown item id. **F**.
3. **J: only the last instance is enchanted** (`addItem` returns the last). **F** (J, fixed) all of them.
4. **M: the module comment said the feature is on.** **F** (off on this dist).
5. Compared and matching: the poll period, the row parse (`id count [enchant]`), the subject/message, the row delete key, the arrival notice.

## 9. IdManager, DatabaseIdManager

Java `IdManager` (the used-id walk), `DatabaseIdManager.cleanDatabase`/`cleanTimestamps` vs `db/queries/world.rs` `load_next_id`, `db/boot.rs`, `db/commands/mod.rs`.

1. **V: the next object id could collide after a restart.** Java walks `characters`, `items`, `clan_data`, `itemsonground` and `messages`; the port seeded from characters and items only, so a clan id or a mail id from the top of the range could be handed out again. **F** all five tables. Migration: none; the seed only rises.
2. **M: the cleanup ran out of order and missed tables.** Java deletes `items` orphans before the item side tables and `pets`, and `forums` before `posts`/`topic`, so one pass catches what the earlier deletes orphan; it also cleans `character_offline_play` and `character_offline_play_group` (by `charId` and `leaderId`). **F** Java's statement order and the two tables.
3. **M: the reference resets were missing.** Java's `UPDATE_QUERIES`: `clan_data.auction_bid_at`, `new_leader_id`, `clan_subpledges.leader_id`, a castle's side back to `NEUTRAL` without an owner clan, a character's clan fields when the clan is gone, `fort.owner`. **F** after the deletes (quoted mixed-case columns for PostgreSQL). Production note: these UPDATEs only touch rows that already point at nothing; on a healthy SQLite database they change nothing.
4. **M: expired timestamps were kept.** `cleanTimestamps` (every boot, not gated) deletes `character_instance_time` rows whose time has passed and `character_skills_save` rows with `restore_type = 1` that have run out. **F** `boot::clean_timestamps`, run after `set_all_offline`.
5. **M: freed ids are not reused.** Java's `IdManager` keeps a bitset and `releaseId` returns ids to it; the port's allocator is a monotonic counter from the seed. Left: the configured id range is wide enough for the counter; changing the allocator would change how every id is handed out in production.
6. **M: the wedding cleanup** (`mods_wedding`). Left: the wedding mod is not ported.

## 10. AnnouncementsTable, GlobalVariablesManager, ServerRestartManager, ZoneBuildManager

1. **M: no "Next restart" line at login.** `EnterWorld` with `ServerRestartScheduleEnabled` and `ServerRestartScheduleMessage` sends `CreatureSay(BATTLEFIELD, "[SERVER]", "Next restart is scheduled at <time>.")`, the time `HH:mm` or, when only some weekdays restart, `MMMM d<st|nd|rd|th> HH:mm` (`Locale.UK`), "unknown" when nothing is scheduled. **F** `restart::send_login_notice`, `ChatType::Battlefield` (20). Java computes the text once at boot; the port at each login, which is the same until that restart. Test `the_next_restart_text_follows_javas_format`.
2. **J: `ServerRestartManager` reuses one `Calendar` across schedule entries**, so later entries start from the earlier one's rolled date and `lastRestart` aliases it. The port computes each entry from now (J, fixed, unchanged; now documented).
3. Compared and matching: `AnnouncementsTable` (normal/critical/auto, the delay/repeat, the event announcement type, `//announce` pages; F272 stands), `GlobalVariablesManager` (load, store, the daily-reset keys), `ZoneBuildManager` (the point list, the preview, the `//zone_build` XML output; F162 stands).

## 11. AntiFeedManager

Java `AntiFeedManager` vs `config/dualbox.rs`, `game_loop/client/lobby.rs`, `game_loop/events/tvt.rs`.

1. **M: `AntiFeedManager.check` and the per-IP event registries** (the PvP/karma reward gate). Left: `AntiFeedEnable = False` and every dualbox cap 0 on this dist; the callers live in the clan and death code another batch owns.
2. **M: two doc comments said the caps were 1.** **F** (0: unlimited, as `DualboxCheck.ini` ships).
3. Compared and matching: `DualboxCheckWhitelist` parsing and its extra allowance, the login cap (0) and the event cap (0, skipped at 0 as Java does).

## Behaviour changes other tests may see

- `PunishmentManager::add` takes `now` and replaces a same-type punishment.
- A BAN now sends `SetAccessLevel`/`SetAccountAccessLevel`; tests counting DB or login-link commands around a ban see one more.
- The sell-buff menus and the petition GM pages are Java's html; assertions on the old row text change.
- A restored offline shop sits (a `ChangeWaitType` and action block) and may wear an abnormal marker.
- A petition with only hidden GMs online is refused.
- A target with no `StartingExp` compares against 0, so existing bot-report tests keep their behaviour; one with the component set compares against it.

## Left

- AdminData: User-shaped level for an undefined access level id (none on the dist).
- PetitionManager: petition ids from a private counter.
- SchemeBufferTable: the custom `SchemeBuffer` NPC's pages (NPC not spawned on the dist).
- IdManager: freed-id reuse; the port's allocator stays a monotonic counter.
- DatabaseIdManager: the wedding cleanup (mod not ported).
- AntiFeedManager: `check` and the per-IP registries (disabled on the dist).
