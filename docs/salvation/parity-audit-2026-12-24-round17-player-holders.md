# Parity audit 17: player holders and social (core-model batch 19)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/model/`: `actor/holders/player/{Duel,CursedWeapon,ContactList,Couple,Mentee,Macro,MacroCmd,MacroList,Shortcut,Shortcuts,SubClassHolder,Radar,MovieHolder,DailyMissionDataHolder,DailyMissionPlayerEntry,ArenaParticipantsHolder}.java`, `actor/holders/creature/Hit.java`, `actor/appearance/PlayerAppearance.java`, `actor/enums/player/PlayerClass.java`, `actor/enums/creature/AttributeType.java`, `petition/Petition.java`, `punishment/PunishmentTask.java`, `captcha/Captcha.java`; read alongside: `managers/{DuelManager,CursedWeaponsManager}.java`, `groups/Party.java` (`removePartyMember`), `actor/Attackable.java` (`doItemDrop`), `actor/Npc.java` (`dropItem`), `actor/Player.java` (`doPickupItem`, `addSubClass`, `playMovie`), `network/clientpackets/EnterWorld.java` (chat-ban icon), `dist/.../handlers/punishments/ChatBanHandler.java`, `dist/.../handlers/chat/commands/admin/AdminElement.java`.
Port = `crates/gameserver/src`: `game_loop/combat/duel.rs`, `game_loop/party/membership.rs`, `game_loop/items/{cursed_weapon,ground_items}.rs`, `game_loop/combat/death/rewards.rs`, `game_loop/admin/cursed_weapons.rs`, `game_loop/social/{contacts,mentoring}.rs`, `model/shortcut.rs`, `game_loop/client/shortcuts.rs`, `game_loop/character/subclass.rs`, `game_loop/quests/ctx_player.rs`, `game_loop/admin/effects.rs`, `game_loop/clans/mission.rs`, `game_loop/events/block_checker.rs`, `network/server_packets/combat.rs`, `model/{mod,class_names,stats,petition}.rs`, `game_loop/moderation/{petition,punishment}.rs`, `game_loop/moderation/captcha/`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" with the reason.

The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round17_player_holders_tests.rs`; `duel_tests.rs`, `cursed_weapon_tests.rs`, `round13_skill_tree_item_data_tests.rs`, `round14_pets_clans_daily_tests.rs`, `round16_cc_duels_side_systems_tests.rs` and `servitor_tests/pvp.rs` were moved to the new timings and rules.

## 1. Duel

Java `Duel` (countdown, start, condition check, end, surrender, defeat, party leave) vs `game_loop/combat/duel.rs`. Round 16 listed the first five items while reading the packet senders.

1. **M: the countdown.** Java's `ScheduleStartDuelTask` first runs 3 s after the duel is made; at count 4 it is silent, saves the conditions, teleports a party duel and waits 20 s (for a 1v1 too); counts 3, 2, 1 announce a second apart; 0 says "Let the duel begin!". The port started after 1 s, announced "4 sec" for a 1v1 and paused for party duels only. **F**. Test `the_1v1_countdown_waits_3_then_20_seconds_and_is_silent_at_4`.
2. **M: the 1v1 conditions were saved at the accept**, before the countdown; Java's `savePlayerConditions` runs at count 4 for both kinds. **F** (same test).
3. **M: the end's order.** `endDuel` restores (out of the duel, aura off, `broadcastUserInfo`, vitals), sends the result message, then `ExDuelEnd`; the port sent `ExDuelEnd` first. **F**. Test `a_win_kneels_then_ends_with_the_message_before_ex_duel_end`.
4. **M: a surrender ended the duel at once.** `doSurrender` stops the fight and marks the surrendering side `DUELSTATE_DEAD` and the other `DUELSTATE_WINNER`; the duel is decided at the next 1 s check. **F** (a second surrender is ignored, as `_surrenderRequest != 0`). Test `a_surrender_is_decided_at_the_next_check`.
5. **M: the party `startDuel` sent the panels after the ready/start pair.** Java, per member of team A then team B: cancel the trade, blue/red aura, `broadcastUserInfo`, that member's `ExDuelUpdateUserInfo` to the other team; then `ExDuelReady` and `ExDuelStart` to both teams. **F**. Test `party_duel_panels_come_before_ready`.
6. **V: no kneel and no 5 s pause.** A decided duel (win, surrender, timeout) stops checking, the loser kneels (`SocialAction` 7, every member of a beaten party) and `ScheduleEndDuelTask` ends it 5 s later; the port ended it at the check. **F** (a new `DuelEnd` task; `Duel.finished` holds the result). Same test as 3.
7. **V: no team aura.** `startDuel` sets `Team.BLUE` on side A and `Team.RED` on side B; `restorePlayerConditions` clears it. The port never set `Player.team`. **F**. Tests 1, 3, 5.
8. **V: a cancelled duel restored the vitals.** `CANCELED` runs `restorePlayerConditions(true)`: no HP/MP/CP restore. Only a win, a surrender and a timeout restore. The port restored on every end. **F** (`DuelResult::Timeout` split from `Canceled`). Test `a_cancelled_duel_does_not_restore_vitals`.
9. **M: no `stopFighting`.** On a cancel, a timeout, a declared winner and a surrender every duellist (and their summons) drops the cast, the attack order and the target, with `ActionFailed`. **F**.
10. **M: the 1v1 condition list** (backlog, round9-hp-npc): Java also cancels on `isDuelistInPvp` (a PvP flag, with "The duel was canceled because a duelist engaged in PvP combat." to both) and on a peace, PvP or siege zone (the dist has no NO_PVP zones). Java's order is offline, surrender, timeout, winner, then the 1v1 checks; the port checked the winner before the timeout and had a port-only "a duellist died" check. **F** in Java's order. Test `a_pvp_flag_cancels_a_1v1`.
11. **J (V): a party duel was won at the first knockout.** `onPlayerDefeat` declares the other team winner when `anyMatch(DUELLING)` among the victim's party, i.e. while a teammate still stands, and never when the last one falls (the duel then ran to its timeout tie). The port had ported the quirk. **F** (J, fixed): the other team wins when no member of the victim's team is still fighting. `duel_tests::a_party_duel_fights_in_an_instance_and_returns_everyone` now knocks out both members.
12. **M: leaving the party mid-duel** (`Party.removePartyMember` → `DuelManager.onRemoveFromParty`) was not ported. A member goes back to his saved spot and out of the duel; a leader sends everyone back and the duel ends with no result. Java leaves the duel aura on, sends no `ExDuelEnd`, and for a leader leaves the arena instance standing. **F**, with those three fixed (J). Test `a_member_leaving_his_party_leaves_the_party_duel`.
13. **J: a cancelled party duel stranded the teams.** `restorePlayerConditions(true)` returns before `teleportBack`, and the `CANCELED` branch never destroys the arena. **F** (J, fixed): a cancelled party duel teleports everyone back and closes the arena, without restoring vitals.
14. Kept: Java destroys the arena instance when a party duel is decided, 5 s before the teleport back (members are first ejected by the instance, then teleported home); the port closes it after the teleport. The arena spawn is the fixed grassy-arena pair (Java picks a random spawn from each half of the zone's list).
15. Compared and matching: the durations (120 s / 300 s), the "transported" message at creation, `startDuel`'s 1v1 packet order (ready, start to both, the panels, then both `broadcastUserInfo`), the start music (`PlaySound(1, "B04_S01")`), the 1600 separation, the interruption (a 1v1 only), `onBuff`'s debuff list (no caller in this tree).

## 2. CursedWeapon

Java `CursedWeapon` and its `CursedWeaponsManager` entry points vs `game_loop/items/cursed_weapon.rs`, `admin/cursed_weapons.rs`.

1. **V: the monster drop** (backlog, round13 §7.1.5). `checkDrop` runs from `Attackable.doItemDrop` for the player the drops are rolled for (main damage dealer or top party's leader) and excludes only `Defender`, `Guard`, `GrandBoss`, `FeedableBeast` and `FortCommander`; the drop goes through `attackable.dropItem(player, id, 1)`: scattered within 70 of the corpse, 20 above, in the corpse's instance, reserved for the looter for 15 s. The port rolled for the killer, refused every raid boss and a cursed killer, and put the weapon on the exact spot with no protection. **F**: the roll moved into `rewards::calculate_rewards`' looter block (before the spoil), the exclusion list is Java's, the spot is `ground_items::npc_drop_spot` (extracted from `drop_item_from_npc`), and the weapon is reserved for the looter. Tests `a_raid_boss_may_drop_a_cursed_weapon`, `a_dropped_cursed_weapon_is_the_looters_for_15_seconds`; `cursed_weapon_tests::cursed_killer_still_rolls_the_drop`, `grand_boss_kill_drops_nothing`.
2. **M: the pickup gates.** Java reaches the cursed branch through `addItem`, after `doPickupItem`'s gates (loot protection, a full bag, invulnerability, the combat flag); the port routed a cursed weapon before them. **F**: the route now sits after the gates.
3. **M: the drop announcement** used the monster's coordinates; Java names the looter's region (`addZoneName(player.getX(), …)`), and the earthquake is at the looter too. **F**.
4. **M: `activate` on a mounted picker** (backlog, round13 §7.1.6): Java dismounts first; when the dismount is refused (a wyvern in mid-air) the pickup fails with "You have failed to pick up $s1." and the weapon falls back where the player is. **F**.
5. **M: the wielder's death drop** landed on the exact spot; Java's `_player.dropItem(DEATH, item, killer, true)` scatters it within 25 of the corpse, 20 above, through geodata. **F** (`drop_item_from_player` now takes the drop source, so the cursed weapon keeps its no-decay rule).
6. Compared and matching: `endOfLife` (online and offline arms, the announce, the reset), `increaseKills` (the PK counter overwrite, the stage-up clamp, the `durationLost` decay), `dropIt(killer)`'s `<= disapearChance`, `giveSkill`, `doTransform` (8689 → 302, 8190 → 301), `cursedOnLogin`'s two messages, the two-swords branch of `CursedWeaponsManager.activate`.
7. Left: `increaseKills` sends `broadcastUserInfo` where Java sends `updateUserInfo`; `CursedWeaponsManager.controlPlayers` at boot stays with its backlog line (a manager, not this holder).

## 3. ContactList, Couple, Mentee

1. `ContactList` vs `social/contacts.rs` (backlog: not compared): `add`'s guard order (already listed, own name, 100 cap, unknown name, case-insensitive duplicate), the messages, `remove`'s two guards and message, `restore`'s filter (`db/queries/character_load.rs`). Matching.
2. `Couple` is the wedding mod's `mods_wedding` row (`CoupleManager`, `Wedding.ini` `AllowWedding = False` on this dist). Left: not ported (a custom mod switched off); `social/couple_action.rs`, which the coverage row named, is the unrelated couple social action.
3. `Mentee` vs `social/mentoring.rs` (`member`, `online_int`, `remember`): the live name/class/level while online, the cached row otherwise, `isOnlineInt` 1/2/0 (offline shop = 2). Matching.

## 4. Macros and shortcuts

1. **M: a panic in the macro store.** `MacroList.registerMacroInDb` cuts the `commands` string with `setLength(255)` (characters); the port cut 255 *bytes* with `String::truncate`, which panics when the cut lands inside a multi-byte character (a macro with Cyrillic text). **F** (cut at 255 characters). Test `macro_commands_are_cut_at_255_characters`.
2. **M: `remove_skill_shortcuts` sent one `ShortcutInit` for several slots** (backlog half, round16 §4.4): `Player.removeSkill` calls `deleteShortcut` per slot, each sending `ShortcutInit` and re-lighting the auto shots. **F** (each slot through `delete_shortcut`). Test `removing_a_skill_resends_the_panel_per_slot`.
3. Compared and matching: `registerMacro`'s id allocation (from 1000, skipping taken ids; ADD vs MODIFY), `deleteMacro`'s shortcut cascade, `restoreMe`'s tokenizer; `registerShortcut`'s ITEM check and shared reuse group, `deleteShortcut`'s soulshot disarm, `restoreMe`'s stale ITEM slot drop and the etc-item reuse group, `updateShortcuts`.
4. Left: the SHORTCUT-command macro refusal stays with its backlog line (a port rule awaiting the user's decision); `updateShortcuts` keeps the slot's `characterType` where Java writes 1 (the client ignores it for skills).

## 5. SubClassHolder

Compared: the defaults (`BaseSubclassLevel`, its exp, vitality 0 until `addSubClass` sets the max), the dual-class exemption from `MaxSubclassLevel` (`progression::exp_cap`), the vitality clamp. Left (M): a stored subclass row is not clamped on restore to `[BaseSubclassLevel, MaxSubclassLevel]` (Java's `setLevel`/`setExp` clamp); the port writes only in-range rows, so only a config change between sessions shows it.

## 6. Radar, MovieHolder

1. `Radar` (backlog, round14 §6.7 and round15 §6.1): Java's marker set is read only by `removeMarker`, `removeAllMarkers` and `loadMarkers`. `loadMarkers` has no caller in this tree, and `Quest.removeRadar`/`clearRadar` are called by no script, so the set is never observed. `addMarker`'s two packets are sent by `QuestCtx::add_radar` and the drop-search board. Resolved: no change.
2. `MovieHolder` vs `admin/effects.rs` (`play_movie_group`, `handle_escape_scene`, `stop_movie`): the busy refusal, abort attack (not cast), stop move, the teleporting skip, the escapable flag, the 50 % vote. Matching (the round 14 J fix for stale viewers kept).

## 7. Daily missions, ArenaParticipantsHolder, Hit

1. `DailyMissionDataHolder.isDisplayable` vs `clans/mission.rs`: main-class-only, dual-only, class restriction, not-available hiding, one-time. `DailyMissionPlayerEntry`'s fields. Matching.
2. `ArenaParticipantsHolder` vs `events/block_checker.rs`: the team lists, `getPlayerTeam`, the broadcast; `checkAndShuffle`'s over-move stays fixed (F51).
3. `Hit` vs `server_packets::combat::hit_flags`: MISSED alone on a miss, then CRITICAL, SHOT_USED, BLOCKED (HP-blocked target or a shield), the grade int. Matching.

## 8. PlayerAppearance, PlayerClass, AttributeType

1. `PlayerAppearance`: the visible name/title fallbacks and the visible clan data (`hides_clan`: cursed, or the Ceremony of Chaos' anonymous name, the only `setVisibleClanData` caller; no dist transform has a name or title). Matching.
2. `PlayerClass` vs `model/class_names.rs`: all 155 entries compared by script (id, name, mage flag, race, parent, enum order). Matching.
3. `AttributeType` vs `model/stats.rs` `Element`: client ids, `getOpposite`, `findByClientId`; `findByName`'s case-insensitive match is the admin element command's (`admin/character.rs`). Matching.

## 9. Petition, PunishmentTask, Captcha

1. **M: petition ids** (backlog, round16-admin-services): `new Petition` draws `IdManager.getNextId()`, so the receipt number the player and GM see is an object id; the port counted from 1. **F** (`World::alloc_object_id`, the manager's counter only when the pool is dry). Test `a_petition_id_comes_from_the_object_id_pool`.
2. **V: no `NO_CHAT` visual.** `EnterWorld` starts `AbnormalVisualEffect.NO_CHAT` 5.5 s after a chat-banned login, and `PunishmentTask.onEnd` stops it. The port never showed it. **F** (a `ChatBanVisual` task; the visual rides `AdminVisuals`). Java stops it only for a CHARACTER chat ban, leaving it on a player whose account/IP/HWID ban ended (J, fixed: every released player). Test `a_chat_ban_shows_no_chat_after_login_until_it_ends`.
3. Compared and matching: `Petition.endPetitionConsultation` (the reject line, the two responder messages, the feedback prompt and vote), `sendResponderPacket`'s `RESPONDER_MISSING`; `PunishmentTask`'s start (store, handler `onStart`), expiry timer and `onEnd` dispatch; `Captcha`'s letters, word length, crest id range and image constants.
4. Left (M): `PunishmentTask.onEnd` keeps the row with `expiration = now` (a history); the port deletes it (only active rows are ever read). A punishment started already expired (a negative time) is applied and stored by the port; Java skips `onStart` and the store.

## Left

- **M** Duel: the arena closes after the teleport home, not when the duel is decided; the arena spawns are the fixed pair, not a random spawn from each half of the zone's list — §1.14.
- **M** CursedWeapon.increaseKills broadcasts UserInfo where Java sends it to the wielder only — §2.7.
- **M** Couple (wedding mod, `AllowWedding = False`) not ported — §3.2.
- **M** Shortcuts.updateShortcuts keeps the slot's characterType (Java writes 1) — §4.4.
- **M** SubClassHolder: a stored subclass level/exp is not clamped on restore to the configured range — §5.
- **M** PunishmentTask: an ended punishment's row is deleted (Java keeps it with `expiration = now`); a punishment started already expired is applied and stored — §9.4.
