# Parity audit 16: skills, shortcuts, macros, abilities and progression windows (network batch 10)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/network/`: `clientpackets/{RequestSkillList,RequestMagicSkillList,RequestSkillCoolTime,RequestShortcutReg,RequestShortcutDel,RequestMakeMacro,RequestDeleteMacro,RequestChangeToAwakenedClass}.java`, `clientpackets/{ability,awakening,sayune,mentoring,training,settings}/*.java`, `serverpackets/{SkillList,SkillCoolTime,AcquireSkillDone,ExNewSkillToLearnByLevelUp,ShortcutInit,ShortcutRegister,SendMacroList,ExBasicActionList,ExStorageMaxCount,ExChangeToAwakenedClass,GMHennaInfo}.java`, `serverpackets/{ability,awakening,sayune,mentoring,training,settings}/*.java`, with what they lean on: `model/actor/holders/player/{Shortcuts,MacroList}.java`, `model/actor/request/SayuneRequest.java`, `Player.java` (`sendSkillList`, `getSkillList`, the storage limit getters, the shortcut/macro wrappers, `getAbilityPoints*`, `recalcHennaStats`), `itemcontainer/PlayerInventory.removeItem`, `stat/PlayableStat.addExp`'s tail, `SkillTreeData.hasAvailableSkills`, `managers/MentorManager.java`.
Port = `crates/gameserver/src`: `network/enter_world.rs` (`skill_list`, `ex_basic_action_list`, `ex_storage_max_count`), `network/server_packets/{skill,shortcut,mentoring,training,movement,quest,gm_view,manor}.rs`, `network/client_packets/shortcuts.rs`, `game_loop/client/{dispatch,shortcuts,settings}.rs`, `game_loop/skills/{mod,ability,acquire}.rs`, `game_loop/space/sayune.rs`, `game_loop/social/mentoring.rs`, `game_loop/character/training_camp.rs`, `game_loop/quests/dispatch.rs`, `game_loop/items/item_lock.rs`, `game_loop/net/persistence.rs`, `model/mentoring.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" with the reason.

Line numbers on the port side are from before this pass. The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round16_skill_progression_windows_tests.rs`. Every server packet of the batch was compared byte for byte against its `writeImpl`.

## 1. Skill list and reuse packets

Java `RequestSkillList`, `RequestMagicSkillList`, `RequestSkillCoolTime`, `SkillList`, `SkillCoolTime`, `AcquireSkillDone`, `ExNewSkillToLearnByLevelUp`, `Player.sendSkillList`/`getSkillList` vs `game_loop/client/dispatch.rs`, `game_loop/skills/mod.rs`, `network/enter_world.rs` `skill_list`, `network/server_packets/skill.rs`, `game_loop/combat/death/progression.rs` `notify_new_skills`.

1. **M: toggles were not listed last.** `SkillList.writeImpl` sorts the rows by `isToggle()`, so toggles (T, TG, AU) close the list. The port wrote the `HashMap`'s order, which also changed from one send to the next. **F** sorted by (toggle, id). Test `skill_list_puts_toggles_last_and_ends_with_zero`.
2. **M: the closing int was -1.** `_lastLearnedSkillId` is 0 unless `sendSkillList(id)` set it; the port wrote -1 on every list. **F** 0 (the learn path still patches the learned id in).
3. **M: `SkillCoolTime` listed toggles and auras.** Java's constructor drops a timestamp whose skill `isNotBroadcastable()` (T, TG, AU, A5, A6), so the client never greys a stance's icon. **F** `skill_cool_time` takes the skill data and drops those; a key that is a shared reuse group finds no such skill and stays in (the reuse map keeps only the key). Rows are now in key order. Test `skill_cool_time_leaves_out_toggles`.
4. **M: display id/level and the 300 ms debounce.** `sendSkillList` writes `getDisplayId`/`getDisplayLevel` and runs 300 ms later, once per burst. Left: only two custom skill files set a display id; the debounce is the F131 decision (one update per change) — the backlog line stays.
5. Compared and matching: the row layout (passive int, level short, sub-level short, id, reuse group, disabled byte, enchantable byte), the clan-skill disabled flag on negative reputation, `isEnchantable` (an enchant route for the id and level), `getSkillList`'s filters (block-action skills, alchemy skills, `displayInList`) and the transform branch (`allowOnTransform` = passive, plus the transform's skills), `sendSkillList`'s trailing `AcquireSkillList`, `RequestMagicSkillList`'s object-id check, `SkillCoolTime`'s `reuse > 0 ? reuse : remaining` and `max(1, remaining / 1000)`, `AcquireSkillDone` (no body) at the alchemy learn and the class change, `ExNewSkillToLearnByLevelUp` on a gained level with `hasAvailableSkills` (Divine Inspiration, auto-get and forgotten-scroll rows skipped, the next level of a known skill or level 1 of an unknown one).

## 2. Shortcuts

Java `RequestShortcutReg`, `RequestShortcutDel`, `ShortcutInit`, `ShortcutRegister`, `Shortcuts.java`, `PlayerInventory.removeItem` vs `game_loop/client/shortcuts.rs`, `network/server_packets/shortcut.rs`, `network/client_packets/shortcuts.rs`, `game_loop/items/item_lock.rs`.

1. **V: a used-up or moved item stayed on the panel.** `PlayerInventory.removeItem` calls `removeItemFromShortcut`, which deletes the first ITEM slot holding the item and re-sends `ShortcutInit`. The port only pruned stale item slots at login, so the last potion drunk, an item sold, deposited or traded kept its slot until the next login. **F** `shortcuts::remove_item_from_shortcut`, run from the removal funnel (`item_lock::drop_requests_of_removed`, after every packet and every tick) before the request cleanup, as Java orders them. Test `an_item_leaving_the_bag_leaves_the_panel`.
2. **M: deleting a shot's slot left its auto-use on.** `Shortcuts.deleteShortcut`: an ITEM slot holding an `EtcItemType.SOULSHOT` item disarms that shot (`removeAutoSoulShot`, `ExAutoSoulShot(id, false, 0)`), and after the panel every shot still armed is sent `ExAutoSoulShot(id, true, 0)`. The port skipped both ("no auto-soulshot system", which has since been ported). **F** `delete_shortcut`; `EtcItemType` gains `Soulshot`. Test `deleting_a_shot_shortcut_disarms_its_auto_use`.
3. **M: the shot disarm on an item that left the bag.** In Java the shortcut goes before the item leaves, so a shot running out also sends the disarm through this path. Left: the port's funnel runs after the removal, so it no longer knows the item id; running out of a shot disarms it on its own path.
4. **M: `remove_skill_shortcuts` sends one `ShortcutInit` for several slots.** Java's `removeSkill` deletes slot by slot, one panel each. Left: same end state, fewer packets.
5. Compared and matching: both layouts per type (ITEM's enabled/character-type, shared reuse group, two zeros, augment options and visual id; SKILL's short level/sub-level, the C5 byte and the trailing ints; the four id-only types), the type clamp (outside 1–6 is NONE), `slot % 12`/`slot / 12`, the page gate 0–19, ITEM registration only for an item in the bag with its shared reuse group, the unconditional echo and `sendSkillList`, `updateShortcuts` (echo per slot, level and sub-level), login's stale-item pruning and EtcItem reuse group, `ShortcutInit` after every delete.

## 3. Macros

Java `RequestMakeMacro`, `RequestDeleteMacro`, `SendMacroList`, `MacroList.java` vs `game_loop/client/shortcuts.rs`, `network/server_packets/shortcut.rs`, `model/shortcut.rs`.

1. **M: a second macro with a name in use was accepted.** `RequestMakeMacro` refuses a name another macro (another id) already has, `equalsIgnoreCase`, with `ENTER_THE_NAME_OF_THE_MACRO`. **F**. Test `a_macro_name_in_use_is_refused`.
2. **M: the checks ran in another order.** Java: empty name, command length over 255, more than 48 macros, the name in use, description over 32. The port checked the length first and the name third, so a request failing two checks got another message. **F** Java's order; lengths count UTF-16 units as `String.length()` does. Test `an_empty_macro_name_is_reported_before_the_command_length`.
3. **M: the port refuses macros with a SHORTCUT command (SM 810).** Java accepts them. Left: a deliberate anti-AFK deviation (a macro that presses a slot holding a macro loops forever); it now runs after Java's checks. Needs the user's call to keep or drop.
4. **J: deleting an unknown macro id.** Java sends `SendMacroList(0, null, DELETE)`, which throws in `writeImpl`; the port sends nothing (unchanged).
5. Compared and matching: `SendMacroList` (update id, macro id unless LIST, count, has-macro byte, body unless DELETE, 1-based command index), `MacroUpdateType` ids (ADD 1, LIST 1, MODIFY 2, DELETE 0), the 12-command cap, the type clamp, id allocation from 1000 skipping used ids, MODIFY for an unknown id, the delete's shortcut cascade (one `ShortcutInit` per slot), `sendAllMacros`.

## 4. Action bar, storage limits and the GM henna window

Java `ExBasicActionList`, `ExStorageMaxCount`, `GMHennaInfo` vs `network/enter_world.rs`, `network/server_packets/gm_view.rs`.

1. **V: `ExStorageMaxCount` wrote the quest-item capacity and the extra slots in each other's place.** Salvation's Java writes `_inventoryExtraSlots`, then `_inventoryQuestItems`. The port kept a swap made for an earlier chronicle's protocol-110 client. **F** Java's order; `passives.rs`'s `ex_storage_max_count_reports_the_configured_capacities` updated with it. If the Salvation client's quest tab shows N/0 after this, the swap was right for this client too and should come back with a note.
2. **M: freight and clan-warehouse slots were hard-coded.** Java writes `ALT_FREIGHT_SLOTS` and `WAREHOUSE_SLOTS_CLAN` (200 on this dist; the port wrote 150), and the private warehouse from `WAREHOUSE_SLOTS_DWARF`/`NO_DWARF`. **F** from the config. Test `storage_max_count_reads_the_config_limits`.
3. **M: the limits multiplied the base.** Java's getters add `getValue(stat, 0)` to the config base; the port finalized the stat over the base. **F** base plus the bonus alone (no dist skill multiplies these stats, so the numbers do not change today).
4. **M: `ExStorageMaxCount` is not sent while `isSubclassLocked()`, and goes out 300 ms late, once per burst.** Left: the port's class change is one tick; the debounce is F131 (backlog line kept).
5. **M: `ExBasicActionList` order.** Java writes `ActionData`'s `HashMap` key order; the port writes the file's order. Left: the same ids; the client lays the action window out itself.
6. Compared and matching: `GMHennaInfo` (eight stat shorts in INT, STR, CON, MEN, DEX, WIT, LUC, CHA order from all worn dyes, 3 slots, the worn regular dyes as `(id, 1)`, the premium slot's id, raw duration and class check).

## 5. Awakening

Java `RequestChangeToAwakenedClass`, `ExChangeToAwakenedClass`, `awakening/RequestCallToChangeClass`, `awakening/ExCallToChangeClass` vs `game_loop/quests/dispatch.rs`, `network/server_packets/quest.rs`.

1. Compared and matching: the accept/refuse read (`readInt() == 1`, refusal answers `ActionFailed`), the change-class call's gates (dead, in a party, under 85, not `FOURTH_CLASS_GROUP`) before the global listeners, both layouts (`ExCallToChangeClass`'s class, message flag and the optional `1`). The awakening script behind the listener was not re-read (quest scripts come last).

## 6. Ability points

Java `ability/RequestAbilityList`, `RequestAbilityWndOpen`/`Close`, `RequestAcquireAbilityList`, `RequestChangeAbilityPoint`, `RequestResetAbilityPoint`, `ExAcquireAPSkillList`, `ExShowAPListWnd`, `ExCloseAPListWnd`, `Player.getAbilityPoints*` vs `game_loop/skills/ability.rs`, `network/server_packets/skill.rs`.

1. **M: `setAbilityPointsUsed` notifies `ON_PLAYER_ABILITY_POINTS_CHANGED` on every call** — each learned skill and the reset's zero. The port notifies once per learn and not on the reset. Left: the only listener (Q10811) reads the points used, which the single call after the learn gives it; a reset to 0 completes nothing.
2. Compared and matching: points = `max(0, level − 84)`, the used-points variable per base/dual class, every gate in Java's order with its message (plain subclass, `AbilityLearnRequest` held, no points, level, awakened, Olympiad, event), the learn's parse (level < 1 or a repeat voids the list), the tree/row/column sort, the three refusals (points spent in the tree, prerequisites, points left), the reset's store/requester gate, messages and SP cost, the 300 ms follow-ups, `ExAcquireAPSkillList` (enable, reset SP, points, used, the known tree skills at exactly their tree level), the two window packets.

## 7. Sayune

Java `sayune/RequestFlyMoveStart`, `RequestFlyMove`, `ExFlyMove`, `ExFlyMoveBroadcast`, `ExNotifyFlyMoveStart`, `SayuneRequest.java` vs `game_loop/space/sayune.rs`, `network/server_packets/movement.rs`.

1. **J: a jumper who logged out mid-flight woke up where the last hop left them.** `SayuneRequest.onLogout` puts the character back at the map's start when at or before a junction, else at the path's last point — but Java calls it from `onPlayerEnter`, where no request is open, so it never runs. **F** (J, fixed) `sayune::on_logout`, from `store_and_remove_player` before the position is saved. Tests `logging_out_on_a_straight_path_lands_at_its_end`, `logging_out_before_a_junction_goes_back_to_the_start`.
2. Compared and matching: the jump button's gates and messages (zone, open request, awakened or `FreeJumpsForAll`, summon out, chaotic, other requests, the map-id and unhandled-map messages), `move` (`findEntry`, the branch pick, START/MULTI_WAY/ONE_WAY, the selector's choices, the request closing past the end, the missing-map message), both flight layouts, the 1000 broadcast radius, the 1 s button re-arm.

## 8. Mentoring

Java `mentoring/*.java`, `MentorManager.java` vs `game_loop/social/mentoring.rs`, `network/server_packets/mentoring.rs`, `model/mentoring.rs`.

1. **M: mentees were listed in bond order.** `MentorManager` keeps a mentor's mentees in a map keyed by the mentee's id, so `ExMentorList` lists them by id. **F** the bond list is kept sorted (`Mentoring::add`). Test `mentees_are_listed_by_id`. (Backlog line from round 14 §9.1 removed.)
2. Compared and matching: `validate`'s checks in order with their messages (online, awakened mentor, penalty with days/hours/minutes, self, level 86+, subclass, three mentees, already a mentee), the decline messages, the bond's messages and both lists, the cancel from either side (buff cancel, all-offline check, penalty, the F106 name), `ExMentorAdd` (name, active class, level), `ExMentorList` (type 1/2/0 including the awakened would-be mentor, online 1/2/0), `ListMenteeWaiting` (F107 pages; Java writes every candidate on page 1 only).

## 9. Training camp and key mapping

Java `training/NotifyTrainingRoomEnd`, `ExTrainingZone_Admission`, `ExTrainingZone_Leaving`, `settings/RequestKeyMapping`, `RequestSaveKeyMapping`, `ExUISetting` vs `game_loop/character/training_camp.rs`, `network/server_packets/training.rs`, `game_loop/client/settings.rs`, `game_loop/client/dispatch.rs`.

1. Compared and matching: the room end (F121: the sender's own training only, the return spot dropped), the hold's release (skills, invulnerability, visibility, immobilization, teleport back, the leaving packet), `ExTrainingZone_Admission` (minutes, seconds, `multiplier × exp(level) × rate / max duration`, sp = exp / 250 × multiplier); `RequestKeyMapping` answering nothing with `StoreCharUiSettings` off and an empty layout for one never saved, `RequestSaveKeyMapping` (size then bytes, signed bytes joined by tabs, a zero size ignored), `ExUISetting` (length then the bytes).

## Left

- §1.4 `SkillList` display id/level (custom skills only) and the 300 ms debounce (F131; backlog line stays).
- §2.3 The shot disarm when a shot item leaves the bag (the removal funnel runs after the item is gone).
- §2.4 One `ShortcutInit` for several skill slots removed together.
- §3.3 The SHORTCUT-command macro refusal: deliberate deviation, needs the user's decision.
- §4.4 `ExStorageMaxCount`'s subclass-lock gate and 300 ms debounce.
- §4.5 `ExBasicActionList` id order.
- §6.1 `ON_PLAYER_ABILITY_POINTS_CHANGED` once per learn, none on the reset.

## Behaviour changes other tests may see

- `ExStorageMaxCount`: ints 9 and 10 swapped (extra slots, then quest items); clan warehouse 200 and freight from the config.
- `SkillList` rows are ordered (toggles last, then by id) and end in 0, not -1.
- `SkillCoolTime` leaves out toggle/aura reuses and lists rows by key.
- An item leaving the bag whole while on the panel sends a `ShortcutInit`.
- Deleting a shortcut sends `ExAutoSoulShot(id, true, 0)` for every armed shot after the panel.
- A macro whose name another macro has is refused.
