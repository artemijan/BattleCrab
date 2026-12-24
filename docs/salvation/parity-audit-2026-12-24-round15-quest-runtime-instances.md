# Parity audit 15: quest runtime, instances, variables (core-model batch 16)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/model/`: `script/{QuestState,QuestTimer,InstanceScript,LongTimeEvent,QuestSound,Faction}.java`, `script/timers/{TimerExecutor,TimerHolder}.java`, `announce/{Announcement,AutoAnnouncement,EventAnnouncement}.java`, `instancezone/{Instance,InstanceTemplate}.java`, `variables/{AbstractVariables,AccountVariables,ClanVariables,ItemVariables,PlayerVariables}.java`, with the parts of `script/Quest.java` (`getTimers`, `onTimerEvent`/`onTimerCancel`, `sendNpcLogList`, `startQuestTimer`), `actor/Npc.java` (`onDecay`'s timer stops), `actor/Player.java` (`deleteMe`'s timer loop, `destroyItemByItemId`), `managers/InstanceManager.java` (`parseInstanceTemplate`), `data/xml/DoorData.java` (`parseDoor`) and `spawns/{SpawnTemplate,SpawnGroup,NpcSpawnTemplate}.java` they lean on. Port = `crates/gameserver/src`: `game_loop/quests/{ctx,ctx_player,ctx_ui,ctx_npc,ctx_instance,timers,dispatch}.rs`, `model/quest.rs`, `game_loop/space/instances.rs`, `data/instance_data.rs`, `game_loop/events/long_time_event.rs`, `game_loop/upkeep/announcements.rs`, `game_loop/character/faction.rs`, `network/server_packets/quest.rs`, `model/components/player.rs`, `model/clan.rs`, `game_loop/helpers/lookup.rs`, `game_loop/net/persistence.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" and the reason.

Line numbers on the port side are from before this pass. The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round15_quest_runtime_instances_tests.rs`.

`script/Quest.java` itself (the script API) is model batch 15's this round; where a `QuestState` or timer behaviour starts in `Quest.java` (`startQuestTimer`'s duplicate refusal) it is named here and left to that batch.

## 1. QuestState

Java `QuestState.java` vs `game_loop/quests/ctx.rs` (`set_var`, `set_cond`, `set_state`, `start_quest`, `exit_quest`, `exit_quest_type`, `set_restart_time`), `game_loop/quests/ctx_player.rs` / `ctx_ui.rs` (memo state), `model/quest.rs` (`cond`, `cond_bit_set`, `updated_cond_flags`, `is_now_available`).

1. **V: a `cond` write did not send the NPC log list.** `QuestState.set(COND_VAR, …)` ends with `getQuest().sendNpcLogList(getPlayer())` on every `cond` write, the same value again included (only the private `setCond(cond, old)` returns early for an unchanged value, so no QuestList and no mark then). The port sent nothing after a `cond` write; the client's quest tracker counts were refreshed only where a script called `send_npc_log_list` itself. `startQuest` therefore sends the log twice in Java (once from the `cond` write, once at its end). **F** `set_var` sends it after every `cond` write (not from a simulated probe, not for a script without a quest id, as `start_quest` already had it). This also settles the backlog item on Q764/765's repeated `setCond(2, true)`: Java sends the log list and the middle sound, and so does the port now. Tests `start_quest_sends_what_java_sends`, `set_cond_sends_the_log_list_even_unchanged`.
2. **M: `setState` to the state already held sent a QuestList.** Java returns before anything when `_state == state`. **F** `set_state`. Test `set_state_to_the_same_state_sends_nothing`.
3. **M: `exitQuest(repeatable, true)` on a quest not under way played no sound.** Java's private `exitQuest(boolean)` returns for a quest not STARTED, but the public `exitQuest(boolean, boolean)` plays `ITEMSOUND_QUEST_FINISH` after it all the same (and so does `exitQuest(QuestType, boolean)`, which the port already matched). **F** `exit_quest`. Test `exit_quest_not_started_still_plays_the_finish_sound`.
4. **M: `getMemoState`/`getMemoStateEx` read the variable whatever the state.** Java answers 0 unless STARTED; `isMemoState` has no gate and reads the variable as it is. The port's readers had no gate, and `is_memo_state` went through `memo_state`, so gating the reader alone would have gated it too. **F** `memo_state`/`memo_state_ex` gate on STARTED, `is_memo_state` reads the variable. Test `memo_state_reads_zero_until_started`.
5. Compared and matching: the `_simulated` guards (the port's simulated context is inert, a recorded deviation), the completed-step flags (round 5), `getCond`/`isCond` (0 unless STARTED), `getCondBitSet`, `getInt` on a missing or non-numeric value, `setCond(value, playQuestMiddle)`'s STARTED gate, `startQuest`'s CREATED gate (no Salvation quest is custom), `exitQuest`'s registered-item removal, row deletion and repeatable/COMPLETED split, `exitQuest(QuestType)` (DAILY stamps the restart time, `ON_PLAYER_QUEST_COMPLETE` fires for every kind), `setRestartTime` (F116), `isNowAvailable`.

## 2. QuestTimer, TimerExecutor, TimerHolder

Java `QuestTimer.java`, `TimerExecutor.java`, `TimerHolder.java`, `Quest.{getTimers,onTimerEvent,onTimerCancel,startQuestTimer,cancelQuestTimer}`, `Npc.onDecay`, `Player.deleteMe` vs `game_loop/quests/timers.rs`, `game_loop/quests/ctx_npc.rs` (`start_quest_timer*`, `cancel_quest_timer`), `game_loop/quests/dispatch.rs` (`handle_quest_timer`), `game_loop/net/persistence.rs`, `game_loop/npc/mod.rs` (`despawn_npc`).

1. **M: a logout left the player's timer holders answering `hasTimer`.** `Player.deleteMe` only cancels each holder's task and leaves the holder in the executor, keyed by the `Player` object; the character's next login is a new object, so nothing ever matches the old holder again. The port keys by the character id, which the next login reuses, and re-keyed the stopped holder, so `has_timer` answered true for the new session (a script gating on it would refuse to start its timer). The shared stop also matched an NPC whose object id happened to equal a character id. **F** the logout path drops the player's holders (`timers::drop_player_timer_holders`); `stop_timer_holders` (NPC decay) matches the NPC only and keeps Java's stopped-holder behaviour. Test `a_logout_leaves_no_timer_for_the_next_login`.
2. **M: NPC decay does not cancel a `QuestTimer`.** `Npc.onDecay` → `stopQuestTimers` cancels every `startQuestTimer` carrying the NPC. Left: the port's `start_quest_timer` binds the context NPC by default where a Java script may have passed `null`, so cancelling on decay would cut timers Java keeps; each call site would need checking first. Scripts guard their timer handlers on the NPC being alive.
3. **M: `startQuestTimer` with a live same-key timer.** Java refuses the new one (the old keeps its time); the port supersedes it. Left: `Quest.java` (batch 15), and a deliberate, documented choice in `ctx_npc.rs`.
4. **M: no player-less or repeating `QuestTimer`.** Left: the port's `QuestTimer` hangs off the player; the player-less Java timers are scheduled tasks of their own (`npc/area.rs`) or `getTimers()` holders.
5. Compared and matching: `addTimer`/`addRepeatingTimer` cancel a same-key holder first (`isEqual`: event, NPC, player), `scheduleAtFixedRate(time, time)` for a repeating holder, `onTimerPostExecute` before `onTimerEvent` (a one-shot leaves the map, a repeating one stays), `cancelTimer`, `hasTimer`, the stopped-holder behaviour on NPC decay. `onTimerCancel`: no Salvation script overrides it. `cancelTimers(event)`/`cancelTimersOf(npc)` have no generic port; the scripts that call them (Kartia, Tersis Herald, Memory of Disaster, Kimerian, Balthus) cancel by key, audited with those scripts.

## 3. QuestSound, Faction

Java `QuestSound.java`, `PlaySound.java`, `Faction.java` vs `network/server_packets/quest.rs` (`quest_sounds`, `play_sound*`), `game_loop/character/faction.rs`.

1. Compared and matching: every sound name the port plays against the enum (the others are only used by scripts as literal names), the `PlaySound` shape (quest: type 0, no object, no position), `getSound`'s fall-through to a new `PlaySound` (the port takes any name). The eight factions' ids and per-level point tables, `getPointsOfLevel`'s clamps (the port caps points at the last level, round 11).

## 4. Announcements

Java `Announcement.java`, `AutoAnnouncement.java`, `EventAnnouncement.java`, `Broadcast.toAllOnlinePlayers(String, boolean)` vs `game_loop/upkeep/announcements.rs`, `game_loop/events/long_time_event.rs` (`greet`).

1. Compared and matching: the row shape and `type` ordinals, `restartMe` (count reset, first said after `initial`), `run` (each line said while `_currentState` is -1 or above 0, the count down, again after `delay`), the auto kinds' chat type (`CRITICAL_ANNOUNCE` for `AUTO_CRITICAL`, empty speaker), `deleteMe` stopping the timer, `updateMe` leaving a running timer as it is. `EventAnnouncement.isValid` (between the event's dates) is the port's "event active" test; it goes with `stopEvent` in both.

## 5. LongTimeEvent

Java `LongTimeEvent.java` vs `game_loop/events/long_time_event.rs`.

1. **M: out-of-range dates did not roll over.** `SimpleDateFormat("dd MM yyyy")` is lenient: `30 02 2030` is the 2nd of March, `32 03` the 1st of April, day `00` the last day of the month before, month `13` January of the next year. The port clamped the day to the month's end and refused a month outside 1–12. **F** `parse_date` rolls over as Java does (no dist config has such a date). Test `event_dates_roll_over_like_simple_date_format`.
2. **J: `destroyItemsOnEnd` messaged everyone online.** Java calls `destroyItemByItemId(…, -1, …, sendMessage = true)` on every player, so each one holding none of the item is told `INCORRECT_ITEM_COUNT_2`. The port touches only the holders (J, fixed, unchanged; now documented).
3. **M: a broken config.** Java's `parseDocument` throws after assigning the dates (drop period outside, start not before end), the reader catches it, and the constructor still starts or schedules the event with empty lists; the port returns the half-read event too. Left: no dist config is broken.
4. **M: the dates are midnight UTC; Java's are server-local.** Left: the port keeps no time zone (as the siege schedule).
5. Compared and matching: the 21/11-character period forms (the current year for `dd MM-dd MM`), `dropPeriod` defaulting to `active` and its containment check, the lists read only for an event to come or under way, `destroyItemsOnEnd` read always, the drop chance (`%` or 0), the drop/spawn/item validity checks, `startEvent` (spawns until the end, the on-enter line to everyone online, the end scheduled), `stopEvent` (drops, shrines, items, the end line, the announcement), the shrines and drop period (F262). `respawnTime` is not read: no dist config sets one.

## 6. Instance

Java `Instance.java`, `SpawnTemplate.getGroupsByName`, `SpawnGroup`, `NpcSpawnTemplate.{spawn,despawn}` vs `game_loop/space/instances.rs`, `game_loop/quests/ctx_instance.rs`. The lifecycle (enter, persistence, countdowns, exits, logout, re-entry, eject) was audited in parity-audit-2026-12-22 §C; this pass covered the rest.

1. **M: `openCloseDoor` toggled a door already in that state.** Java opens only a closed door (`if (!door.isOpen()) door.openMe()`) and closes only an open one; the port set the state and broadcast the status every time. **F** `open_close_door` leaves a door already so. Test `open_close_door_leaves_a_door_already_so`.
2. **M: spawn-group names were case-sensitive.** `getGroupsByName` uses `equalsIgnoreCase` (so do `isSpawnGroupExist` and `getNpcsOfGroup`); the port compared exactly in `spawn_group`, `despawn_group` and `QuestCtx::instance_group_npcs`. **F** all three ignore case. Test `spawn_group_names_ignore_case`.
3. **M: `spawnGroup` returns every NPC the group's lines hold** (`getSpawnedNpcs`, earlier spawns and corpses included); the port returns this call's NPCs. Left: only matters for a group spawned twice whose result a script walks; not traced script by script.
4. **M: the `ON_INSTANCE_CREATED`, `ON_INSTANCE_DESTROY` and `ON_INSTANCE_STATUS_CHANGE` listeners** have no generic dispatch; the scripts that use them (Kartia's helpers, Baylor, Octavis, Tauti, Zaken and others) do the work at their own call sites. Left: audited with each script.
5. Compared and matching: `setParameter`/`getParameters` and the `INSTANCE_STATUS` key (`status`, `set_status`, `get_var`/`set_var`), `addAllowed`/`isAllowed`, `getNpc`, `getNpcs(ids)`, `getAliveNpcs` (with and without ids or class), `getNpcsOfGroup(name, !isDead)`, `despawnGroup`, `removeNpcs`, `getDoor`, `getPlayers`/`broadcastPacket` (members), `getRemainingTime`, `setDuration`'s empty-destroy cancel (no observable difference: the shorter end destroys first), `destroy`'s order.

## 7. InstanceTemplate

Java `InstanceTemplate.java`, `InstanceManager.parseInstanceTemplate`, `DoorData.parseDoor` vs `data/instance_data.rs`, `game_loop/space/instances.rs`.

1. **M: `duration="0"` ended the instance at once.** `setDuration` takes only a positive value, so a zero (or negative) duration leaves Java's default -1, never ending; the port took 0 and `Instance.removePlayer`'s `getDuration() == 0` arm, dead in Java, destroyed on the last leave. **F** the parse keeps only a positive duration (no dist template has 0).
2. **J: instance doors have 1 HP in Java.** `parseDoor` writes `baseHpMax = 1` into every parsed node as a guard for templates with no HP, and the instance's `<doorlist>` node merges over the door template with it, so every instance door copy has 1 HP. The port keeps the template's HP (J, fixed; now documented at `spawn_instance_doors`). Backlog line removed.
3. **M: `<time eject>`, `<misc allowPlayerSummon>`, `<rates>`, a RANDOM exit and WHITELIST/BLACKLIST buff removal are not read.** Left: no dist template has any of them (all 22 `<removeBuffs>` are `ALL`, exits are FIXED or ORIGIN); the eject time is the config default, as Java's for every dist template.
4. Compared and matching: the `<time empty>` (only non-negative), `maxWorlds`, the name from `InstanceNames.xml`, FIXED/RANDOM enter, FIXED exit (first location) and ORIGIN, `removePlayerBuff` ALL (player, servitors, pet; effects that outlast death stay), `calculateReenterTime` (a fixed time wins; day/hour/minute with `DAY_OF_WEEK`, UTC as noted in the code), the group mask and `getEnterGroupType`/`getEnterGroup`, `validateConditions`/`applyConditionEffects` (round 1), `<parameters>` (param, skill, location), `isPvP`.

## 8. InstanceScript

Java `InstanceScript.java` vs `game_loop/space/instances.rs` (`enter_instance`, `teleport_in`, `bring_in`, `finish_instance`, `exit`), `game_loop/quests/ctx_instance.rs`.

1. Compared and matching: `enterInstance`'s order (the instance the player is allowed in, another template refused with its SM; else the enter group, the conditions unless GM, `maxWorlds`, each member's other instance and re-entry penalty with the whole group told, create, allow and enter each, the condition effects, `ON_ENTER` penalty), `teleportPlayerIn` (enter location; a missing one leaves the player), `teleportPlayerOut` (`ejectPlayer`), `finishInstance(player[, delay])`, `isInInstance`, `showOnScreenMsg`. The script's `onEnter` override is the port's `on_instance_enter`, called after the teleport.

## 9. Variables

Java `AbstractVariables.java`, `PlayerVariables.java`, `AccountVariables.java`, `ClanVariables.java`, `ItemVariables.java`, `StatSet` getters vs `model/components/player.rs` (`PlayerVariables`, `AccountVariables`), `game_loop/helpers/lookup.rs`, `model/clan.rs` (`ClanVariables`), `db/` (`character_variables`, `account_gsdata`, `clan_variables`, `item_variables`).

1. Compared and matching: the tables and columns, the string form of each typed `set`, `getBoolean` (`Boolean.parseBoolean`), `getIntegerList`/`setIntegerList` and `getIntegerMap`/`setIntegerMap` (an empty one removes the key), `remove`. Java's added/modified/deleted tracking and one-minute deferred save net out to the same rows as the port's wholesale flush (player) or write-through (account, clan); only the moment of the write differs. Java throws on a non-numeric `getInt` where the port answers the default; no stored value is non-numeric. `NpcVariables` is an in-memory map (n/a).

## Behaviour changes other tests may see

- Every `cond` write now sends an `ExQuestNpcLogList` after its QuestList/mark; `start_quest` sends two. Packet-sequence assertions around `set_cond`/`start_quest` for quests with an id gain them.
- `set_state` to the current state sends no QuestList.
- `exit_quest(_, true)` on a quest not started plays the finish sound.
- `memo_state()`/`memo_state_ex()` read 0 for a quest not STARTED; `is_memo_state` reads the variable.
- A logout drops the player's `getTimers()` holders (`script_timers.len()` falls by them).
- `open_close_door` to the current state broadcasts nothing.

## Left

- QuestTimer: NPC decay does not cancel it (call sites bind the context NPC by default); no player-less or repeating QuestTimer; `startQuestTimer` supersedes instead of refusing (fixed at merge by batch 15: a pending timer now refuses a restart) — §2.2–2.4.
- LongTimeEvent: a broken config still loads its dates; dates are UTC — §5.3–5.4.
- Instance: `spawnGroup` returns only this call's NPCs; the `ON_INSTANCE_CREATED/DESTROY/STATUS_CHANGE` listeners live in each script — §6.3–6.4.
- InstanceTemplate: `<time eject>`, `allowPlayerSummon`, `<rates>`, RANDOM exit and WHITELIST/BLACKLIST buff removal not read (no dist template has them) — §7.3.
