# Parity audit 21: shift-click windows, user actions, the `voice` bypass

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `dist/game/data/scripts/handlers/`: `actions/shiftclick/{Door,Item,Player,StaticObject,Summon}ShiftClick`, `actions/user/{InstanceZoneInfo,TeleportBookmark}`, `bypass/npc/VoiceCommand` (8 files, the "ported, round 7" rows never audited), with the parts of `clientpackets/Action`, `WorldObject.onActionShift`, `ActionShiftHandler`, `InstanceType`, `Player.setTarget`, `HtmlUtil.getGauge`, `Door`/`DoorTemplate`, `CastleManager`/`FortManager`/`ClanHallData`, `ItemManager.createItem`/`ResetOwner`, `serverpackets/ExInzoneWaiting`, `VoicedCommandHandler` and `chat/channels/ChatGeneral` they call; plus a check of every **n/a** row of `coverage/scripts-handlers.md` (§4). Port = `crates/gameserver/src/game_loop/admin/{shift_click,gm_util,mod}.rs`, `game_loop/combat/target.rs` (`handle_action`), `game_loop/client/{actions,bypass,user_commands}.rs`, `game_loop/social/chat/mod.rs` (`voiced_command`).
Severity: V = visible in ordinary play (or ordinary GM use), M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test); otherwise "Left:" and the reason.

The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round21_shiftclick_user_actions_tests.rs`.

There are no `partial` rows outside `chat/commands/voiced/` (those belong to the voiced-command batch running in parallel).

## 1. The shift-click dispatch and `DoorShiftClick` / `StaticObjectShiftClick`

Compared and found matching: `Action` case 1 sends a GM to `onActionShift` for every object and a non-GM to `onAction(player, false)` unless it is an NPC with `AltGameViewNpc` (False on this dist); `onActionShift` walks `InstanceType` up to its parent, runs the handler, then always sends `ActionFailed`; each handler's `isGM()` test is the caller's. `Door` → `DoorShiftClick`, `Item` → `ItemShiftClick`, `Player` → `PlayerShiftClick`, `StaticObject` → `StaticObjectShiftClick`, `Servitor`/`Pet` → `Summon` → `SummonShiftClick`, `Trap`/`TerrainObject`/the rest of the `Npc` tree → `NpcShiftClick` (round 10), `EffectPoint` / `TerrainObject` / `FlyTerrainObject` overrides (round 10/13).

`DoorShiftClick`, compared token by token against `data/html/admin/doorinfo.htm`: `StaticObjectInfo(door, true)` before the page; `NpcHtmlMessage(0, 1)`; both gauges (`HtmlUtil.getGauge`: width 250, `min(current, max)`, `(long)(current / max * width)`, image heights 21 / 17, `cellspacing=-13`, the `current / max` cells of `(250 - 10) / 2`); the MP gauge reads `0 / 0` (no door in `DoorData.xml` has `baseMpMax`, and `0.0 / 0` cast to long is 0); `door.getMaxHp()` with the castle upgrade ratio; name, object id, door id, position; nodes 1–2 at `nodeZ`, 3–4 at `nodeZ + height`; fortress / castle by the siege zone holding the door (`checkIfInZone`), "`NAME` Castle"; clan hall by `getClanHallByDoorId` (the world door's id, so an instance copy names the same hall, as the port's id match does); "None" for each that is missing. Every `replace` is `replaceAll`, as the port's.

`StaticObjectShiftClick`: target, `StaticObjectInfo`, the inline page byte for byte (coords, object id, static id, mesh index, `Class: StaticObject`).

1. **M: re-clicking an already-targeted door or static object.** Both handlers call `player.setTarget(target)` without the "already targeted?" test the Player and Summon handlers have, and Java's `setTarget` on an unchanged target still sends `ValidateLocation(target)`. The port's `set_target` returns early on an unchanged target, so the second shift-click sent nothing before the window. **F** `shift_click::retarget`. Tests `a_second_gm_shift_click_on_a_door_revalidates_its_location`, `a_second_gm_shift_click_on_a_static_object_revalidates_its_location`, `a_second_gm_shift_click_on_a_player_does_not_revalidate`.
2. **M: a GM's shift-click on a decoy.** `InstanceType.Decoy`'s parent is `Creature`, not `Npc`, so no shift handler matches: Java sends the bare `ActionFailed` and leaves the target alone. The port's module note filed decoys under `Npc`, and the click reached the NPC branch, which targeted the decoy and served `npcinfo.htm`. The same fact means a player's shift-click with `AltGameViewNpc` on is `onAction(player, false)` (`obj.isNpc()` is false), not the NPC view. **F** (`on_action_shift`'s decoy arm; the decoy exclusion beside the servitor one in `handle_action`). Test `a_gm_shift_click_on_a_decoy_does_nothing`.

## 2. `ItemShiftClick`, `PlayerShiftClick`, `SummonShiftClick`

Compared and found matching:
- `ItemShiftClick`: no target change; `NpcHtmlMessage(0, 1)` with the inline page byte for byte: the template name in `<title>`, object id, item id, `getOwnerId()` (the loot claim from `createItem(LOOT)`, cleared by `ResetOwner` after 15 s or the raid interval; 0 for an item a player dropped, since `Inventory.dropItem` sets owner 0: the port's lazy `owner_until_tick` gives the same value), `getLocation()` as `Location.toString` (`[Location] X: … Y: … Z: … Heading: …`), `Class: Item`.
- `PlayerShiftClick`: target only when not yet targeted, then `AdminCommandHandler.onCommand(gm, "admin_character_info " + name, true)`, which still asks the access table and the confirm flag.
- `SummonShiftClick`: the same with `admin_summon_info`, for servitors and pets (both carry `ServitorOf` in the port).

No divergence.

## 3. `InstanceZoneInfo`, `TeleportBookmark`, `VoiceCommand`

Compared and found matching:
- `InstanceZoneInfo` (action 90): `ExInzoneWaiting(player, false)`: shown flag `!hide`, the current instance's template id or -1, every re-entry time in seconds left. The port shares `send_inzone_waiting` with the `/instancezone` user command.
- `TeleportBookmark` (action 64): Java's body is empty; the port's arm is empty.
- `VoiceCommand`: the handler is picked by the first word, lower-cased (`voice`); `length > 7` and a `.` at index 6; the command name runs from index 7 to the first space after it, trimmed; the parameters are the trimmed rest, or none without a space; an empty name or an unregistered one does nothing (`VoicedCommandHandler.getHandler` is case-sensitive, as the port's match). No chat-ban or level test applies on this path (those are `ChatGeneral`'s, after its own voiced lookup), and the port calls `voiced_command` directly, so none applies there either. The port rebuilds `.name params` and its voiced table splits on whitespace, which hands each handler the same name and words. The voiced handlers' own bodies are the voiced batch's.

No divergence.

## 4. The n/a rows

Each reason was re-checked at `368d1d560b0`:
- `ConditionMasterHandler` and `conditions/{CategoryType,NpcLevel,PlayerLevel}Condition`: `ConditionHandler.getInstance()` is called only by `GameServer` (`executeScript`) and by the three registrations; nothing asks for a factory. Holds.
- `bypass/npc/FindPvP`: registered, but `onCommand` returns false at once while `EnableFindPvP = False` (`Custom/FindPvP.ini`). Holds.
- `chat/channels/ChatRandomizer`: used only by `ChatGeneral`'s faction-specific branch (`EnableFactionSystem = False`). Holds.
- `chat/commands/voiced/{CastleHandler,ClanHandler}`: commented out of `MasterHandler`. `ChangePassword`, `Lang`, `OfflinePlay`, `Wedding`: `MasterHandler` registers them only under `AllowChangePassword`, `MultiLangEnable` (and `MultiLangVoicedAllow`), `EnableOfflinePlayCommand`, `AllowWedding`, all False on this dist. Holds.
- `items/BlessedSoulShots`, `items/EventItem`: no item in the dist names either handler. `skill/conditions/MaxMpSkillCondition`: registered as `MaxMpSkillCondition`, which no `<condition name=…>` uses. The 44 other skill-condition and skill-effect rows: no skill, item or option XML names them (each name searched across `stats/` and the dist XML). Holds.

1. **M: `chat/commands/admin/AdminFakePlayers` was not n/a.** `MasterHandler` registers it whatever `EnableFakePlayers` says, and `admin_fakechat` is in `AdminCommands.xml`. With the system off, `NpcData` skips every `fakePlayer` NPC, so `FakePlayerData` is empty and the command still answers: a bare `//fakechat` throws in `substring(15)` and `AdminCommandHandler` prints the exception (J, fixed: the port answers the usage line); fewer than three words → "Usage: //fakechat playername fpcname message"; an unknown player → "Player not found."; anything else → "Fake player not found.". The port answered "Admin command 'fakechat' is not implemented yet." **F** `gm_util::admin_fakechat`; the row moves to audited. Test `fakechat_answers_with_the_fake_players_off`; the `guard.rs` comment now names the exception line.

## Behaviour changes other tests may see

- A GM's second shift-click on the same door or static object now carries a `ValidateLocation`.
- A GM's shift-click on a decoy no longer targets it or opens `npcinfo.htm`.
- `//fakechat` answers with Java's lines; a bare `//fakechat` is still one system message (`admin_tests/guard.rs` counts one).

## Left

- Left (M, not in this batch): Java's `Player.setTarget` sends `ValidateLocation` on *every* unchanged-target call; the port's `target::set_target` returns early. Only the two shift-click handlers above call it redundantly among this batch's units, and they are fixed locally; whether other callers (outside this batch) reach that case was not surveyed.
- Left (M, not in this batch): `DecoyClick` is a plain `setTarget` on every click; the port's NPC branch sends a second click on a targeted decoy to `interact_with_npc` (round 10's click-handler unit).
- Left (M, not in this batch): `ItemClick`'s refused mercenary ticket also sets the target and idles the AI; the port sends the message only (round 10's unit).
