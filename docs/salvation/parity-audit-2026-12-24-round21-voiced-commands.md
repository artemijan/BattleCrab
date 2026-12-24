# Parity audit 21: voiced commands (admin batch A4, voiced half)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `dist/game/data/scripts/handlers/chat/commands/voiced/`: `AutoPlay` (777 lines), `AutoPotion`, `Banking`, `ChatAdmin`, `Online`, `Premium`, `ExperienceGain`, `Offline`, with `handlers/chat/channels/ChatGeneral.java` (the voiced split), `handlers/MasterHandler.java` (registration gates), `data/xml/AdminData.hasAccess`, `config/AdminCommands.xml`, `StatSet.{get,set}IntegerList`, `SkillData.getSiegeSkills`, `SkillOperateType`, and `dist/game/config/Custom/{AutoPlay,AutoPotions,Banking,ChatModeration,OnlineInfo,PremiumSystem,OfflineTrade}.ini`. Port = `crates/gameserver/src/game_loop/`: `social/chat/mod.rs` (`voiced_command`, `run_voiced`, banking, online), `automation/{play,use_items,potions}.rs`, `admin/moderation.rs` (`voiced_chat_admin`), `admin/premium.rs` (`show_premium_panel`), `commerce/offline_trade.rs`, `moderation/punishment.rs`, `client/lobby.rs` / `net/persistence.rs` (the login/logout hooks), `model/components/player.rs`.
Severity: V = visible in ordinary play with the feature's switch on, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" and the reason.

These are custom, config-gated features. On this dist: `EnableAutoPlay = False`, `AutoPotionsEnabled = false`, `BankingEnabled = False`, `ChatAdmin = True`, `EnableOnlineCommand = False`, `EnablePremiumSystem = False`, `EnableOfflineCommand = True` (with `OfflineTradeEnable`/`OfflineCraftEnable = True`); `ExperienceGain` is registered unconditionally. Each was compared with its switch on, and severities are given for that case. The port reads every one of those keys.

The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round21_voiced_commands_tests.rs`; `auto_play_tests.rs` was updated where it pinned the old page arguments and the signed `percent`.

General: `sendSysMessage` is a plain `sendMessage` on this dist (`GMStartupBuilderHide = False`), so the `ChatAdmin` replies are `S1_2` lines.

## 1. The voiced dispatch (`ChatGeneral`, `MasterHandler`)

1. **M: the command split.** `ChatGeneral` takes the first `StringTokenizer` token minus its dot as the command when there are two or more tokens (params = everything after the command and one delimiter), else the whole line after the dot. So `.online ` (trailing space) and `. online` name no command and are said aloud. The port took the first whitespace word after the dot, so both ran `.online`. **F** `voiced_command` (Java's split) over `run_voiced(command, params)` (the table). Test `the_voiced_split_is_chat_generals`.
2. **M: `.offline` registration.** `MasterHandler` registers `Offline` only with `EnableOfflineCommand` and an offline mode on; with them off the line is said aloud. The port always consumed `.offline` (the handler then returned silently). **F** the gate moved into `run_voiced`. Test `offline_is_unregistered_without_its_switches`.
3. Compared and matching: the other registration gates (round 2), the handler return value being ignored (`vcdUsed` is "a handler exists").

## 2. ChatAdmin (`.banchat` / `.chatban` / `.unbanchat` / `.chatunban`; `ChatAdmin = True`, so live)

1. **V: the access check.** Java calls `AdminData.hasAccess(command, …)` with the bare command; `AdminCommands.xml` lists `banchat`, `chatban`, `unbanchat`, `chatunban` at level 30. The port asked for `admin_banchat`, which is not in the table, so only the master level could use the commands (a level-30 moderator got nothing). **F**. Test `a_level_30_moderator_chat_bans_by_the_bare_command_right`.
2. **V: the handler itself.** The port routed to `//chatban`-style code with its own replies ("Player 'x' has been chatbanned.", "Usage: //chatban …", numeric char ids for offline players). Java: usage "Usage: .banchat name [minutes]" / "Usage: .unbanchat name" when there are no params; the name through `CharInfoTable.getIdByName` ("Player not found!"); then "Player not online!", "Player is already punished!", "You can't ban yourself!", "You can't ban a GM!", "You can't ban moderator!" (the target holds the same right); reason "Chat banned by moderator", punisher the moderator's name; "Player NAME chat banned for N minutes." / "… chat banned forever."; the target hears "Chat banned by moderator NAME" and gets the `NO_CHAT` visual. Unban: "Player is not chat banned!", "Player NAME chat unbanned.", "Chat unbanned by moderator NAME", visual off. The minutes token counts only when all digits. **F** `admin::moderation::voiced_chat_admin` (replaces `admin_ban_chat` / `admin_unban_chat`, which nothing else used); `punishment::set_no_chat_visual` is now `pub(crate)`. Tests `chat_admin_refuses_in_javas_words`, `a_player_without_the_right_gets_nothing`.
3. **J: "forever" lasted no time.** Java bans until `now + minutes · 60000`, so with no minutes the expiration is `now` and the ban ends as it starts, while the reply says "forever". **F** (J, fixed): no minutes is a permanent ban. Test `a_chat_ban_without_minutes_is_permanent`.
4. **J: a minutes value past `int`** throws in Java's `Integer.parseInt`; here it is capped at `i32::MAX` minutes. **F** (J, fixed).

## 3. Banking (`BankingEnabled = False`)

1. **J: no inventory update for the add.** Java adds the goldbars (or adena) through `getInventory().addItem`, which sends no `InventoryUpdate`, so the client does not show them until something else refreshes the bag. **F** (J, fixed) `bank_add` sends the update. Test `banking_shows_the_new_goldbar`.
2. **M: a failed take** (`reduceAdena`/`destroyItemByItemId` false) returns before the add in Java; the port added regardless of `take_items`'s result. **F**.
3. Compared and matching: the three texts, the `>=` checks, `sendMessage = false` on the take (update, no "disappeared" line), the config counts.

## 4. Premium (`EnablePremiumSystem = False`)

1. **M: number format.** The rates are Java `float`s printed by `Float.toString` ("x1.0", "x2.0"); the port printed `f64` with `{}` ("x1", "x2"), despite its comment. **F** (`{:?}` on the `f32` product). Test `the_premium_panel_prints_javas_floats`.
2. **M: markup.** The premium layout has no space before `x`, a space (two for Rate SP) before `<br1>`, and its own rule texts ("Premium accounts CAN NOT BE TRANSFERED.", "Premium account effects ALL characters in same account.<br><br><br>", no leading space); the normal layout's drop/spoil rows carry a stray `<br>` after the row and the last one `<br><br>`; "Premium Info & Rules" is a raw `&`. The port reused one row format and the normal rules for both. **F** row by row.
3. Compared and matching: the gate, `NpcHtmlMessage(5)`, `RATE_* × PREMIUM_RATE_*`, the date format. Left: the dates are UTC (no time-zone crate; existing documented deviation).

## 5. Online, ExperienceGain, Offline, AutoPotion

1. `Online` (`EnableOnlineCommand = False`): compared and matching — `World.getPlayers().size()` (offline shops included), the singular/plural texts.
2. `ExperienceGain` (live): compared and matching — the `EXPOFF` variable, the messages only on a change, the listener's "alive" condition, the `EnterWorld` notice and re-arm.
3. `Offline` (live): compared and matching apart from §1.2 — `PRIVATE_STORE_ALREADY_CLOSED` + `ActionFailed` without a store, `ActionFailed` in an instance, a vehicle or when `canLogout` fails, then the `DO_YOU_WISH_TO_EXIT_THE_GAME` dialog.
4. `AutoPotion` (`AutoPotionsEnabled = false`): compared and matching — the level message, the four aliases, the enable/disable texts.

## 6. AutoPlay (`EnableAutoPlay = False`)

The task loops are round 14's; this section is the voiced script.

1. **V: the sub-pages showed no list.** `Skills.htm` / `Items.htm` / `Potion.htm` carry `%skills%` / `%items%`; the port replaced `%list%`, so each page showed the raw token. **F**.
2. **V: page arguments.** Java's rows send `.playskills PAGE ID` (and the footer `.playskills PAGE`); the port read the first argument as the id, so Java-shaped presses (and paging) did nothing useful. **F** `use_items::handle_voiced`: `params.split(" ")`, page from the first, id from the second. Tests `the_skill_page_filters_and_pages`, `auto_play_tests::{the_skill_page_sorts_buffs_from_attack_skills, the_potion_page_is_one_slot}` (updated).
3. **M: the lists' filters** (backlog line removed). Skills: no siege skills (19034, 19035, 247, 326), passives, toggles (`T`/`TG`/`AU`) or `DisabledSkillIds`; a press counts only for a listed skill. Supply items: etc items outside `DisabledItemIds` with a continuous (`A2`–`A6`, `DA2`, `DA4`, `DA5`) non-`HP_RECOVER` skill; potions: etc items with an `HP_RECOVER` skill; one entry per template. The port listed every known skill and every item with a skill. **F** `skill_entries`, `item_entries`. Test `the_item_pages_filter_by_skill_kind`.
4. **M: paging and rows.** Seven rows a page (`countPageNumber`), a page past the last shows the last, icon + name + zoom-in/zoom-out button per row (unchosen names in `B09878`), "No skills/items/potions found.", the Previous / "Page N of M" / Next footer. The port listed everything as checkbox links. **F** `page_body`.
5. **J: row background.** Java alternates on a `row` counter it never increments, so every row is black. **F** (J, fixed): every other row.
6. **J: a non-numeric page or id** throws (nothing is sent); a page below 1 throws in `subList`. **F** (J, fixed): page 1, no toggle.
7. **M: switches on the pages.** Java opens each page whatever `EnableAutoSkill`/`Item`/`Potion` say and only refuses the toggle; the port refused the whole page. **F**. Test `a_switched_off_page_opens_but_does_not_toggle`.
8. **M: the main panel's buttons.** Java's `%skill_button%` / `%item_button%` / `%potion_button%` / `%status_button%` are full table blocks with back/fore textures, and the potion block holds the "HP Percent (%percent%)" edit box with its Apply button (`.play percent $percentbox`), replaced before `%percent%`. The port sent bare buttons and no percent box, so the percentage could not be set from the panel. **F** (Java's blocks as consts). Test `the_main_panel_has_the_percent_box`.
9. **M: `.play` params** are lower-cased and split on single spaces; `percent` needs `StringUtil.isNumeric` (digits only), so `percent -5` changes nothing (the port clamped it to 0). **F**; `auto_play_tests::the_panel_toggles_each_setting` updated. J, fixed: a digit string past `int` (Java throws) reads as over 100.
10. **M: `AutoPlayPremium`** answers a non-premium player with an `ExShowScreenMessage` (5 s), the same chat line and `ActionFailed`; the port returned silently. **F**. Test `the_premium_gate_explains_itself`.
11. **M: `.play stop`** runs `stopAutoUseTask`, which resets the skill order even when the player was not playing; the port reset it only from a running loop. **F**.
12. **V: login/logout persistence was not ported.** Java's `ON_PLAYER_LOGOUT` writes `AUTO_USE_ACTIONS` (2 = attack), `AUTO_USE_BUFFS`, `AUTO_USE_SKILLS`, `AUTO_USE_ITEMS`, `AUTO_USE_POTION` and `AUTO_USE_SETTINGS` (options, playing, pickup, mode, short range, potion %, respectful) to `PlayerVariables`; `ON_PLAYER_LOGIN` sends `AutoPlayLoginMessage` as an `ANNOUNCEMENT` from "AutoPlay", reads them back and, with `ResumeAutoPlay`, restarts a player who left playing. The port parsed `ResumeAutoPlay` and `AutoPlayLoginMessage` and used neither; the panel reset at every login (its component doc claimed otherwise). **F** `play::on_login` (from `lobby.rs`, beside the other login listeners) and `play::on_logout` (from `persistence.rs`, before the save is gathered); `AutoPlaySettings::options` added to carry the first entry. Tests `the_panel_survives_a_relog`, `without_resume_the_loop_stays_off`.
13. **J: the potion is never saved.** Java's logout writes back `getVariables().getInt(AUTO_USE_POTION)` — the value read at login — instead of the potion chosen now. **F** (J, fixed): the current potion.
14. **J: resume starts half the feature.** Java's login resume calls only `startAutoPlay`, so `AutoUseTaskManager` (buffs, skills, items, potion) stays off until the player stops and starts again. **F** (J, fixed): auto use follows auto play in the port, as after `.play start`.
15. **J: a malformed or short variable** throws in `getIntegerList` / `settings.get(n)` and aborts the listener; here bad entries are skipped and a short settings list keeps the defaults. **F** (J, fixed).
16. Compared and matching: the registration gate, the checkbox/radio tokens and the inverted range box, `start`/`stop`, the single potion slot, `hasNegativeEffect` filing (round 14).

## Left

- AutoPlay `.playskills`: servitor and pet skills (`getServitors()`, `getPet()`, `PetSkillData`) are not listed — the auto-use loop cannot cast them yet (backlog "Auto use: servitor/pet skills"). Clan and other transient skills Java keeps in the same map are not listed either (the port keeps them outside the `SkillBook`); and Java's `getAllSkills()` is hash ordered, the port's list is by id.
- AutoPlay `.playskills`: Java strikes a learned skill that shares id and level with a worn item's skill; the port's item skills never enter the `SkillBook`, so such a skill stays listed.
- Premium: the dates are UTC, not the server's zone (existing deviation).
- Dispatch: the `voice` bypass rebuilds a `.cmd params` line for `voiced_command`; a bypass with an empty params string (`voice .play `) now becomes a trailing-space line that names no command, where Java's bypass runs the handler with `""`. The bypass is another unit's; it can call `chat::run_voiced(command, params)` directly.
