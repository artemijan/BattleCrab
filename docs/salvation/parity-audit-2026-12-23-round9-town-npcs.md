# Parity audit 9: town NPCs and services (scripts batch 1)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation` (script paths below are under `dist/game/data/scripts/`).
Port = `crates/gameserver/src/` (paths below are relative to it).
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Status (2026-12-23): both V are fixed (**F**); of the five J findings three are changed to what Java means and two already were.

Covered: batch 1 ("Everyday town NPCs and services") of `coverage/scripts-ai-instances-events.md`'s "Suggested next audits", 36 units:
`ai/others/` AdenReconstructorManager, AdventureGuildsman, AdventurersGuide, ArenaManager, BlackJudge, BlackMarketeerOfMammon, DelusionTeleport, DimensionalMerchant, HermuncusMinion, LaVieEnRose, Mammons, MentorGuide, MysteriousWizard, NameChangeTicket, NornilTeleportDevice, NpcBuffers (NpcBufferAI, NpcBufferData, NpcBufferSkillData, NpcBuffers, NpcBuffersData), StarStones, SymbolMaker, TeleportToFantasy, TeleportToRaceTrack, TeleportToUndergroundColiseum, TeleportWithCharm, TersisHerald, TrainingCamp, VillageMasters/ClassTransferTalk, WeaverOlf; `custom/` SellBuff/SellBuffBypassHandler, SellBuff/SellBuffCommandHandler, ShadowWeapons; `features/SkillTransfer`; `village_master/` ProofOfCourage, ProofOfJustice.

Each script was read against its port line by line: NPC bindings (start/talk/first-talk/spawn/kill/skill-see), every event and the html buttons that send it (all `Script <Name> …` bypasses in the dist were listed and matched to a handler), checks (level, class, category, race, items, adena, PC points, clan), prices, pages, NpcString ids (checked against `NpcStringId.java`), teleport points, timers. The shared code they call was read where a script's behaviour depends on it: `game_loop/social/mentoring.rs` (MentorGuide's listeners), `game_loop/character/training_camp.rs`, `game_loop/npc/area.rs` (the Mammons' hourly move), `game_loop/commerce/sell_buffs.rs`, `game_loop/character/skill_transfer.rs`, the `Script` bypass routing (`game_loop/client/bypass.rs`, `game_loop/quests/dispatch.rs`) and the NPC cast paths (`game_loop/npc/cast.rs`, `game_loop/skills/cast/`).

Findings: V 2, M 0, J 5.

## ArenaManager (`scripts/ai/others/misc_npcs.rs`)

1. **V: the buff package lands one buff of six.** Java `ArenaManager.onEvent` `Buff` (96-110) takes 2000 adena and runs `SkillCaster.triggerCast(npc, player, skill)` for each of the six arena buffs: each lands at once. Port `scripts/ai/others/misc_npcs.rs:101` (before the fix) sent each through `npc::cast::start_cast`, a cast with hit time; each call replaces the NPC's `Casting` component and its launch, so only the last (Arena Berserker Spirit) took effect and the player paid 2000 adena for one buff. The delayed CP/HP recoveries (Java 117, 126: `npc.doCast`) went through the same `start_cast`, skipping the use-condition gate `doCast` runs. **F**: `Buff` trigger-casts each buff (`QuestCtx::npc_trigger_cast_on_player`); the recoveries go through `QuestCtx::npc_cast` (the checked `doCast`). The local `trigger_cast` helper is gone. Test: `others_scripts_tests::arena_manager_buff_package_lands_all_six`.

## TeleportToRaceTrack (`scripts/ai/others/teleport_to_race_track.rs`)

1. **V: the Monster Race Track buttons did nothing.** Java's script has only `onEvent` (71-97), answering `TELEPORT` (`equalsIgnoreCase`): a gatekeeper sends the player to the track and stores `MONSTER_RETURN`; the Race Manager (30995) sends them back to the stored gatekeeper's town, or to Dion. Every button on the dist (`html/teleporter/<id>.htm` of the eleven gatekeepers, `html/default/30995.htm`, `31210.htm`) sends `bypass -h Script TeleportToRaceTrack TELEPORT`. Port `scripts/ai/others/teleport_to_race_track.rs:91` (before the fix) had the logic in `on_talk`, reached only by the bare `Script TeleportToRaceTrack`, which no html sends; the event fell through to the trait's default `on_event` and nothing happened, both ways. (The tests sent the bare form, so they passed.) **F**: the logic is in `on_event` for `TELEPORT` in any case; `on_talk` answers nothing, as Java has no `onTalk`. The two existing tests send the event now. Test: `quests_tests::engine::race_track_gatekeeper_answers_only_the_teleport_event` (plus `teleport_to_race_track_round_trips_via_monster_return`, `race_manager_without_monster_return_falls_back_to_dion`, updated).

## ClassTransferTalk (`scripts/ai/others/village_masters/class_transfer_talk.rs`)

1. **J: Devon's Assassin pages answer nothing.** Java `ClassTransferTalk.onEvent` (122-129) lists Devon's pages `32160-02` to `32160-09`, but his fighter page `32160-07.html` links `32160-10.html` ("Assassins"), which links `32160-11.html`; both files ship. The port served the same list (`PAGES`, `DEVON, 2..=9`, line 76). Franco's missing pages (`32153-03` to `-06`) were already served. **F**: Devon's range is `2..=11`. Test: `ai_others_tests::devon_serves_the_assassin_pages`.

## BlackMarketeerOfMammon (`scripts/ai/others/black_marketeer_of_mammon.rs`, datapack)

1. **J: the success page's Back button is dead.** `ai/others/BlackMarketeerOfMammon/31092-04.html` line 4 has `action="Quest BlackMarketeerOfMammon 31092-01.html"`: no `bypass`, and `Quest` is no handler verb on this chronicle (`ScriptLink` registers only `Script`), so the client sends nothing. The other pages use `bypass Script BlackMarketeerOfMammon 31092-01.html`. **F** (datapack): the button is `bypass Script BlackMarketeerOfMammon 31092-01.html`. Test: `ai_others_tests::the_black_marketeer_success_page_leads_back`.

The script itself matches: `exchange <n>` with the not-a-number / below-1 / more-than-held pages, `Integer.parseInt` overflow ending the event (port returns nothing), 1:1 ancient adena for adena.

## SellBuff (`game_loop/commerce/sell_buffs.rs`)

1. **J: a re-price ignores the price bounds.** Java `SellBuffBypassHandler` `sellbuffchangeprice` (159-205) parses the price and sets it with no bounds check (only `sellbuffaddskill`, 270-290, checks `SELLBUFF_MIN_PRICE`/`SELLBUFF_MAX_PRICE`); its overflow branch (181) answers "Too big price! Maximum price is …", so the bound is meant. A seller could re-price at 0 or below: `Quest.takeItems` reads a negative count as "all", so a buyer of a negative-priced buff lost the whole stack of the payment item (adena on this dist). Port `game_loop/commerce/sell_buffs.rs:300` (before the fix) kept it "verbatim". **F**: the re-price runs the add's bounds, with the same two messages; the checks are one helper, `price_allowed`, used by both. Test: `sell_buffs_tests::a_re_price_keeps_to_the_price_bounds`; `listing_a_buff_respects_the_price_and_count_limits` now re-prices inside the bounds.
2. **J, already as Java means: the title limit.** Java `sellbuffstart` (112-122) builds `"BUFF SELL: "` plus every word followed by a space, then refuses over 40 characters, so a one-word title of 29 characters (the length the refusal names) is refused by its own trailing space. The port joins the words without the trailing space and allows 29. Left.
3. **J, already as Java means: the add's overflow message.** Java `sellbuffaddskill`'s `NumberFormatException` branch says "Too big price! Maximum price is " + `SELLBUFF_MIN_PRICE`. The port parses the price as a 64-bit number and the max check answers with the maximum. Left.

`SellBuffCommandHandler` (`.sellbuff`, `.sellbuffs` → `send_sell_menu`) matches. In `sellbuffbuyskill` the port looks the holder up before the seller's MP check, Java after; they differ only for a skill the seller does not list, which no menu offers (the seller cannot edit the list while selling), so it was left.

## Compared and found matching

- **AdenReconstructorManager**: Moe and Eeny, a repeating five-minute `SPAM_TEXT` from spawn, three lines a second apart (NpcStrings 1811313-1811315).
- **AdventureGuildsman**: every page event; `index`/first talk by level 40; the PC-point buffs (`buff_group` 120, harmonies 200, `melody <n>` 20 with `npc.doCast`); the lottery ticket and the five prize trades (200,000-point cap, the three pages); the four voucher-for-seal trades (category, voucher, 20 seals, exp, the missing-voucher pages incl. `trade_seal97` reusing `voucher_trader3003b.htm` as Java does); the R/R90/R95/R99 talisman multisells by the first matching `CategoryType` in enum order (checked against `CategoryType.java`). F140-F142 stand.
- **AdventurersGuide**: pages, `index`, `weakenBreath` (level 3+ to 2), the seven group buffs plus a harmony up to level 94, Blessing of Protection under 40 in a first class.
- **BlackJudge**: `weakenBreath`, both pages.
- **DelusionTeleport**: the Pathfinder Worker's `Level` parameter (no spawn on the dist sets it, so every return is Rune), the two hall points, the guardians' scattered return, the variable cleared.
- **DimensionalMerchant**: pages 32478 and -01..-23, `getDimensonalItem` (the premium list or `THERE_ARE_NO_MORE_DIMENSIONAL_ITEMS_TO_BE_FOUND`), the thirteen minion trades (the event coupon taken first, the summon used at once with no pet out).
- **HermuncusMinion**: first talk by awakening, the 85/90 lists less the minion's own place, 150,000 adena, the button html. F137 stands.
- **LaVieEnRose**: pages, `restore_appearance`/`beauty-change`/`beauty-restore` behind the Olympiad and event checks with Java's message and line, the shop helper's five-minute lines (1600058, 1600059, 1600062).
- **Mammons**: pages; the hourly move of all three to one random town (Aden, Giran, Rune; Java's own pairing of ids and location tables), the Blacksmith's random line (1000431-1000433), `AnnounceMammonSpawn`.
- **MentorGuide**: first talk, pages, `exchange` (certificate, level 85, awakened → 40 diplomas, else `33587-04.htm`); the listeners in `mentoring.rs` (mentee added, mentee/mentor on- and offline with the five-minute buff removal, profession change, level change with the coin mail once per level, graduation, mentee left/removed). F103, F104, F109, F111 stand.
- **MysteriousWizard**: Fortress of the Dead (template 254) page, Q10751 cond 6 and 7 pages, `33980-01.html`.
- **NameChangeTicket**: the `ON_PLAYER_BYPASS` listener: the ticket, alphanumeric check, existing-name check, ticket spent, rename with party and clan refresh.
- **NornilTeleportDevice**: the page by `device_place`, `teleport_1`..`_5`.
- **NpcBuffers** (all five files): the six buffer NPCs and their skills, delays and scaling. F144-F147 stand.
- **StarStones**: skill 932 on the nine stones, the 33 % double yield, the 15/50/75 % by skill level, both messages, the stone removed.
- **SymbolMaker**: the eleven NPCs, the four pages, `Draw`/`Remove` (routed to the henna windows).
- **TeleportToFantasy**: `TELEPORT` at the eleven gatekeepers (random isle point, `FANTASY_RETURN`) and at Paddies (stored gatekeeper's town, else the Rune line 1600019 in general chat and Rune).
- **TeleportToUndergroundColiseum**: talk (Paddies and the helper to the coliseum, the managers back to Fantasy Isle), `return`, the numbered manager points. Java's `event.endsWith(".htm")` echo is not ported; the script folder has no page and no html sends such an event.
- **TeleportWithCharm**: Whirpy and Tamil, token/charm taken, Gludin, the refusal pages; reached by the bare `Script TeleportWithCharm` the htmls send.
- **TersisHerald**: the three dragon kills, the screen message to everyone (901900150, 901900151, 14211715), the nine heralds for four hours (re-armed on a second kill), `giveBuff` (Fall of the Dragon unless already on). F139 stands.
- **TrainingCamp**: entry checks in Java's order and messages, premium gate, `info`, `enter`, `4378-04.htm` report, `calculate`, `finish`, the login resume, the exp/sp formula. F120 stands.
- **ClassTransferTalk**: the town masters' two pages, the seven Talking Island masters by race and calling; all other sub-pages.
- **WeaverOlf**: talk page, every unseal event (pins, pouches, clips at `grade - 2`, ornaments), the 200-roll ladder, the failure line 1300162, the no-item and low-adena pages. F138 stands.
- **ShadowWeapons**: the 103 village masters, the four pages by coupons held. F17 stands.
- **SkillTransfer**: pomanders on reaching Cardinal / Eva's Saint / Shillien Saint once per class, removal on cancel, the login count check with the Holy Weapon stance exception. F157 stands.
- **ProofOfCourage**, **ProofOfJustice**: every class list (ids checked against `PlayerClass`), the class-level, proof and class refusal pages, multisells 717 and 718.

## Not reached

- `SellBuffsManager` (core, not a script): the community-board menus the bypasses open are the port's own row html; their layout was not compared with Java's.
- `MentorManager`'s bond bookkeeping and the `ConfirmMenteeAdd` checks (core, outside these scripts) were read only where MentorGuide's listeners call them.
