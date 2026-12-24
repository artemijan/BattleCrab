# Parity audit 14: automation, handler dispatch, flood protection, HTML (core-ai batch B4)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/`: `taskmanagers/{AutoUseTaskManager,AutoPlayTaskManager,AutoPotionTaskManager}.java`, `handler/{ActionClickHandler,ActionShiftHandler,ActionUserHandler,AdminCommandHandler,BypassHandler,UserCommandHandler,VoicedCommandHandler,PunishmentHandler,TargetHandler,AffectScopeHandler,AffectObjectHandler,EffectHandler,SkillConditionHandler}.java`, `util/{FloodProtectorAction,FloodProtectorSettings,FloodProtectors,HtmlUtil,GMAudit}.java`, `cache/HtmCache.java`, with the parts they lean on (`model/actor/holders/player/{AutoUseSettingsHolder,AutoPlaySettingsHolder}.java`, every `getFloodProtectors().canX()` call site, `network/clientpackets/BypassUserCmd.java`, `dist/game/data/scripts/handlers/chat/commands/voiced/AutoPlay.java` for how the auto-use lists are filled). Port = `crates/gameserver/src`: `game_loop/automation/{play,use_items,potions}.rs`, `game_loop/admin/mod.rs`, `game_loop/client/{bypass,flood,dispatch,user_commands}.rs`, `config/flood_protector.rs`, `data/htm_cache.rs`, `game_loop/npc/view.rs` (gauges), `game_loop/community_board/mod.rs` (`send_cb_html`), `crates/commons/src/audit.rs`, `model/components/player.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" with the reason.

Line numbers on the port side are from before this pass. The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round14_automation_handlers_flood_tests.rs`; `auto_play_tests.rs`, `flood_tests.rs` and `gm_restriction_tests.rs` were updated where they pinned the old behaviour.

Auto play is off on this dist (`EnableAutoPlay = False`), so everything in §1–§2 is M here; it would be V on a server that turns it on. Auto potions (§3) are on (`AutoPotionsEnabled = True`).

## 1. AutoPlayTaskManager

Java `AutoPlayTaskManager.java` vs `game_loop/automation/play.rs`.

1. **M: wrong cadence.** Java's pool runs every 700 ms; the port ran auto play on auto use's 300 ms. **F** `play::tick_period()` (7 ticks) and `use_items::tick_period()` (3), scheduled separately in `game_loop/mod.rs`. Test `the_two_loops_keep_their_own_cadence`.
2. **M: wrong defaults.** `AutoPlaySettingsHolder` starts with pickup on, target mode 1 (monsters), respectful hunting on, potion at 50 %; auto actions start empty, so the attack box is off. The port started with everything off, mode 0, potion 0 and attack **on**. **F** `AutoPlaySettings::default`.
3. **M: target mode rules.** `isTargetModeValid` refuses an untargetable creature and an NPC that is invulnerable or hides its name; mode 1 also refuses raids and needs `isAutoAttackable`; mode 3 refuses a peace-zone NPC; mode 0 takes any NPC outside a peace zone or an attackable playable; mode 2 takes attackable playables. The port's mode 0 was "attackable monster", mode 2 found nothing, and no targetable/invul/showName/raid/peace test ran. **F** `mode_allows`, with Java's NPC invulnerability (the classes that never call `setInvul(false)`: plain `Npc`, `Artefact`, `BroadcastingTower`, `CommissionManager`, `FlyTerrainObject`, `RaceManager`, `SchemeBuffer`, `TerrainObject`). The scan now covers players as well as NPCs. Test `an_invulnerable_npc_is_never_a_target`.
4. **M: height window.** Java skips a creature 800 or more units above or below; the port used 180. **F**. Test `a_target_a_few_hundred_units_below_is_still_found`.
5. **M: scan reachability.** Java also needs `canMoveToTarget`; respectful hunting spares the player's own servitors and never applies to playables. **F** both.
6. **M: kept target.** Java keeps working a valid target only while it targets the player or nobody, checks `canSeeTarget` (else drops it), and with a valid target busy elsewhere falls through to loot/scan without clearing it. The port kept any valid target. **F** `run_for_player` / `engage`.
7. **M: busy check.** A queued skill skips the pass in Java. **F**.
8. **M: idle nudge.** Java counts idle passes only while intending ATTACK at a target that is not fighting, with a weapon equipped, and moves `(r+R)·2` past the target (melee) or `r·2` toward it (ranged). The port counted any non-swinging pass, re-issued the attack each time and moved `r·4` past the target. **F** `engage` / `nudge`.
9. **M: Spoil/Sweeper.** With Spoil (254) in the auto skills, a dead monster the player (or looter party) spoiled is walked to and swept with Sweeper (42). Not ported before. **F** `try_sweep`.
10. **M: pickup.** Java needs `isInventoryUnder90(false)` and `canMoveToTarget`, and walks only when not already moving. **F** (`premium_items::inventory_under_90` is now `pub(crate)`).
11. **J: protected loot.** Java checks the distance before protection, so it walks to someone else's protected drop and then stands next to it every pass. **F** (J, fixed): protection is tested before walking.
12. **M: AssistLeader.** Java uses the leader's target only within twice `AltPartyRange`, accepts an `Attackable` or a playable outside the party, and never falls back to its own scan while assisting. **F** `assisted_leader` / `leader_target`. Left: the FOLLOW on the leader when it has no target (the port has no player follow intention; backlog's PlayerClick FOLLOW item is the same gap).
13. **M: config off stops the loop.** Java calls `stopAutoPlay` when `ENABLE_AUTO_PLAY` is off; the port idled with the flag up. **F**. Test `turning_the_feature_off_stops_the_loop`.
14. **M: summon assist.** Java sends idle servitors at the player's target. Left: summon AI is model batch 13's this round.
15. Compared and matching: `startAutoPlay` (`onActionRequest`), `stopAutoPlay` (servitors follow), the short/long range values, `IgnoredAutoPickItems`, the `isMageCaster` meaning.

## 2. AutoUseTaskManager

Java `AutoUseTaskManager.java`, `AutoUseSettingsHolder.java` vs `game_loop/automation/use_items.rs`.

1. **M: buffs in town.** Java breaks the buff loop in a peace zone ("fixes start area issue"); the port cast buffs in town by design. **F**; `auto_play_tests::a_peace_zone_stops_items_and_buffs` now pins Java.
2. **M: attack skills.** Java runs them whenever auto play is on (only the target's peace zone matters), tries them in turn from `_skillIndex`, refuses a self target, clears a queued skill on a dead/missing target, needs `isAutoAttackable`, keeps guards to modes 0/3, and casts with ctrl. The port always tried the first known skill, gated on the player's own zone, and cast without ctrl. **F** `cast_attack_skills` with `AutoUseSettings::skill_index`; `.play stop` resets it. Test `attack_skills_take_turns`.
3. **M: `canCastBuff` / `canUseMagic`.** Java recasts a running buff only within 3 s of its end or at a higher level, compares abnormal levels for another buff of the same type, checks summon-scope buffs against the servitors, the cast range to a playable target, item/charge/MP costs, reuse (`isSkillDisabled`), Spoil on a spoiled monster, and `checkCondition`. The port only skipped a buff already up. **F** `can_cast_buff` / `can_use_magic`. Test `a_running_buff_is_recast_only_near_its_end`.
4. **M: buff target.** Java buffs a playable target in good standing (or in the caster's party), else self-casts unless already under it. **F**. **J, fixed**: Java's `getParty() == getParty()` also holds for two partyless players, which would buff a flagged/red stranger; here it needs a shared party.
5. **M: the buff loop breaks on swinging and teleporting**, and supply items on teleporting. **F**.
6. **M: supply items.** Java also skips an item whose template condition fails or whose skill is on reuse or fails `checkCondition`. **F**.
7. **M: buff vs attack list.** `AutoPlay.java` files a skill with `hasNegativeEffect()` (`effectPoint < 0`) under attack skills; the port filed by `targetType == SELF`. **F** in the `.playskills` toggle (the list is this unit's input); test updated.
8. **M: `isAlikeDead`.** The blocked check counts a faked death. **F**.
9. **M: attach skills.** `canUseMagic` and the buff loop consult `attachSkillList`; the port does not parse that tag. Left: it needs the skill parser (another census), and its normal-cast half, `Skill.getAttachedSkill` in `Player.useMagic` (an Elemental Spike/Crash cast under a stance becomes the element's variant), is not ported either — see Left.
10. **M: servitor/pet skills and the auto actions.** Java looks skills up on servitors and the pet (`PetSkillData`) and runs the auto actions through `ActionUserHandler` with the `BOT_PENALTY` and transform checks. The port uses the player's skills only and models action 2 (attack) inside `play.rs`. Left: summons are model batch 13's; the action loop has only the attack action on this dist.
11. Compared and matching: the potion loop, item reuse handling, the forget-on-missing rules.

## 3. AutoPotionTaskManager

Java `AutoPotionTaskManager.java` vs `game_loop/automation/potions.rs`.

1. **M: `isAlikeDead`.** Java drops a player in a faked death too. **F**.
2. Compared and matching: the one-second cadence, HP/CP/MP order, the "present, not drunk" success flag (kept: it is the configured message), the Olympiad gate, the level gate on the voiced command.

## 4. Handler registries

Java `handler/*.java` vs their dispatch sites.

1. **M: BypassHandler lower-cases the first word.** The bare `Link `/`player_help ` routes on `RequestBypassToServer` matched exact case; `link x` fell to the targetless fallback and lost the dialog anchor (last NPC). **F** `strip_handler_word` (backlog line removed). Test `a_lower_case_link_keeps_its_dialog_anchor`.
2. **M: AdminCommandHandler's runtime notice.** Java tells the GM when a command ran over 5 s. **F** (timed inline; the port has no admin thread).
3. **M: AdminCommandHandler case.** Java's table is case-sensitive (`admin_deleteNpcByObjectId` must be typed that way); the port lower-cases. Left: deliberate, it only accepts more spellings of a valid command.
4. **M: confirm text.** Java says "Are you sure you want execute command …"; the port adds "to". Left: a typo in Java's text.
5. Compared and matching: `AdminCommandHandler.onCommand` (silent non-GM, "does not exist", access, confirm via `DlgAnswer`, GM audit with "no-target"), `UserCommandHandler` with `BypassUserCmd` (GM-only "not implemented"), `VoicedCommandHandler` (case-sensitive first word), `ActionClick/Shift/UserHandler` (instance-type parent walk; the handlers were round 10/12), `PunishmentHandler`, `TargetHandler`, `AffectScopeHandler`, `AffectObjectHandler`, `EffectHandler`, `SkillConditionHandler` (name → handler; unknown names are dropped and listed by `SkillData::gaps()`).

## 5. Flood protection

Java `FloodProtectorAction.java`, `FloodProtectorSettings.java`, `FloodProtectors.java` and the 41 call sites vs `game_loop/client/flood.rs`, `game_loop/client/dispatch.rs`.

1. **V: seed purchases refused.** `RequestBuySeed` charges `Transaction` in its handler (round 4); the dispatch table charged it too, so the handler's check fell inside the window just opened and every non-GM purchase got "You are buying seeds too fast!" (hidden from the suite because fixtures turn the protectors off). **F** table row removed. Test `a_seed_purchase_is_charged_once`.
2. **M: crystallizing was protected.** Java comments out `RequestCrystallizeItem`'s check. **F** row removed (`flood_tests` and the unit test updated). Test `crystallizing_is_not_flood_protected`.
3. **M: silent refusals.** Java words `RequestPackageSend`'s ("You are sending freight packages too fast.") and answers `RequestHennaRemove` and `RequestTargetActionMenu` with ActionFailed; the hoisted gate dropped them silently. **F** `flood::refuse_opcode` / `refuse_ex_opcode` (with the existing MultiSell and BidItemAuction replies moved there). Backlog line removed. Tests `a_flooded_freight_send_is_worded`, `a_flooded_target_action_menu_is_released`.
4. **J: `_punishmentInProgress`.** Java resets it in `finally` right after punishing, so it never blocks anything and every further flooded request re-punishes. The port has no flag and also re-punishes; harmless (ban/jail are idempotent, a kicked client is gone). Left as is.
5. **M: log prefix.** Java prefixes flood log lines with the player name(oid), account or IP by connection state; the port logs the client id. Left: log text only.
6. **M: order against handler checks.** The hoisted gate charges before the handler's own early returns (e.g. `RequestDropItem`'s dead check). Left: the backlog line stays; moving the gates into each handler is a wider change.
7. Compared and matching: the counter (interval, count, log-once, reset), the GM exemption, kick/ban/jail with minutes × 60000 and 0 = forever, the remaining table rows against every call site.

## 6. HTML: HtmCache, HtmlUtil, GMAudit

1. **M: GM html path line.** Java sends `CreatureSay(null, GENERAL, "HTML", path)`; the port sent a system message, and cut the path at the first `data/` anywhere in the absolute path. **F** a general-chat line from "HTML", path relative to the datapack root (`gm_restriction_tests` updated).
2. **M: unterminated comment.** Java's `(?s)<!--.*?-->` leaves a dangling `<!--` in place; the port drops the rest. Left: deliberate (documented), malformed html either way.
3. **M: `CheckHtmlEncoding` skips `data/lang`.** Left: multilingual is off.
4. HtmlUtil compared and matching: `getGauge` (HP/MP, the only ones used), `sendCBHtml` chunking and the multi-edit `1001`/`1002` pair, `countPageNumber` (callers use `div_ceil`). Left: `buildHtmlActionCache` (the per-player html action registry) — backlog line kept; it gates `RequestBypassToServer`, network batch 6's this round.
5. GMAudit: the record is NDJSON in `log/audit/` rather than one text file per GM (design, `commons/src/audit.rs`); the fields match (`name [oid]`, command, target or "no-target"). The other `logAction` callers belong to their own units.

## Behaviour changes other tests may see

- `auto_play_tests`: defaults (pickup on, mode 1, respect on, potion 50, attack off), buffs stop in a peace zone, buff/attack filing by effect point — updated in this pass.
- `flood_tests::flooding_one_slot_does_not_gate_another` and the unit test in `flood.rs` asserted the crystallize row — updated.
- `gm_restriction_tests::a_gm_is_shown_the_path_of_every_html_served_to_them` read a system message — updated to the chat line.

## Left

- Auto play: FOLLOW on the party leader (no player follow intention); servitor assist at the player's target (model batch 13).
- Auto use: `attachSkillList` not parsed, so neither auto use's attach checks nor `Player.useMagic`'s `getAttachedSkill` (stance variants of Elemental Spike 11011/Crash 11017 and the other `attachToggleGroupId` skills) are ported — the cast-side half is V for Feoh wizards; servitor/pet skills and `PetSkillData` lookups; the auto-action loop (`ActionUserHandler`, `BOT_PENALTY`, transform action list).
- `.playskills`/`.playitems`/`.playpotion` pages (datapack voiced script): Java's filters (no passives/toggles/siege/item skills; supply items = etc items with a continuous non-HP_RECOVER skill; potions = HP_RECOVER) and its 7-row paging with icons are not ported; the port lists everything whole.
- Flood: log prefix text; the hoisted gates charge before each handler's own early returns.
- HtmCache: a dangling `<!--` is dropped rather than kept; `CheckHtmlEncoding`'s `data/lang` skip.
- HtmlUtil: the html action registry (`buildHtmlActionCache`).
- AdminCommandHandler: case-insensitive lookup and the confirm text's "to" (deliberate).
