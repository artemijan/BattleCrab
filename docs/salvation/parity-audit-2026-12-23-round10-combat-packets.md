# Parity audit 10: movement, targeting, attack and casting packets (core-network batch 3)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/network/` (the client and server packets named below), with the parts of `model/actor/holders/creature/Hit.java`, `Creature.generateAttackTargetData` (`ssGrade`), `Player.getActiveRubyJewel/getActiveShappireJewel` and `dist/game/data/scripts/handlers/actions/user/SitStand.java` they call. Port = `crates/gameserver/src`: `game_loop/combat/target.rs`, `game_loop/combat/intent.rs`, `game_loop/combat/attack.rs`, `game_loop/space/position.rs`, `game_loop/skills/cast/request.rs`, `game_loop/combat/death/restart.rs`, `game_loop/character/sit_stand.rs`, `game_loop/client/dispatch.rs`, `game_loop/client/flood.rs`, `network/server_packets/{combat,skill,movement}.rs`, `model/brooch_jewel.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise the reason it was left.

Line numbers on the port side are from before this pass. Nothing in this pass was compiled or run; the main agent builds and tests after the merge.

Units: `C:Action`, `C:AttackRequest`, `C:MoveToLocation`, `C:ValidatePosition`, `C:CannotMoveAnymore`, `C:RequestStopMove`, `C:RequestTargetCanceld`, `C:RequestMagicSkillUse`, `C:RequestExMagicSkillUseGround`, `C:RequestDispel`, `C:Appearing`, `C:StartRotating`, `C:FinishRotating`, `C:RequestTargetActionMenu`, `C:BypassUserCmd`, `S:Attack`, `S:MoveToLocation`, `S:MoveToPawn`, `S:StopMove`, `S:ValidateLocation`, `S:TeleportToLocation`, `S:MyTargetSelected`, `S:TargetSelected`, `S:TargetUnselected`, `S:MagicSkillUse`, `S:MagicSkillLaunched`, `S:MagicSkillCanceled`, `S:SetupGauge`, `S:FlyToLocation`, `S:AutoAttackStart`, `S:AutoAttackStop`, `S:ChangeMoveType`, `S:ChangeWaitType`, `S:SocialAction`, `S:StartRotation`, `S:StopRotation`, `S:ExRotation`, `S:DeleteObject`, `S:ActionFailed`, `S:ExMagicAttackInfo`, `S:ExTeleportToLocationActivate`, `S:ChairSit`.

## 1. Clicking and the target (`Action`, `RequestTargetCanceld`, `RequestTargetActionMenu`, `MyTargetSelected`)

Java `Action.java:60-170`, `RequestTargetCanceld.java:40-80`, `RequestTargetActionMenu.java:45-75`, `serverpackets/MyTargetSelected.java:40-50` vs `game_loop/combat/target.rs:236` `handle_action`, `:585` `handle_request_target_canceld`, `:650` `target_info`, `:1202` `handle_request_target_action_menu`, `game_loop/client/dispatch.rs:100-110`, `game_loop/client/flood.rs:229`.

1. **V: a spectator's click was refused without the reason.** `inObserverMode()` sends "Observers cannot participate." (SM 781) before the `ActionFailed` (`Action.java:70-74`); the port sent the `ActionFailed` only. **F** `sm_ids::OBSERVERS_CANNOT_PARTICIPATE` added. Test `a_spectator_cannot_click_anything` (asserts the message).
2. **M: the bot-report penalty did not block clicks.** `Action` refuses with SM 2485 + `ActionFailed` when a `BOT_PENALTY` effect fails `checkCondition(-4)` (`:76-88`). **F** `bot_report::is_action_blocked(world, oid, -4)`.
3. **M: the targeting gate missed ground items and ran late.** `(!obj.isTargetable() || isTargetingDisabled()) && !isGM()` (`:113`) runs for every object, before the instance check. The port had it in the NPC/player branch only, after other checks. **F** moved to the front, for every kind of object.
4. **M: no instance or visibility check on a click.** `obj.getInstanceWorld() != player.getInstanceWorld()` and `!obj.isVisibleFor(player)` each answer `ActionFailed` (`:120-131`). **F** `helpers::instance_of` and, for a player target, `visibility::char_info_sight`. Test `action_refuses_bad_ids_and_other_instances`.
5. **M: a click during a pending request went through.** `getActiveRequester() != null` refuses (`:134-139`). **F**
6. **M: `onActionRequest` ran before the checks.** Java ends spawn protection at `:141`, after every refusal above; the port called it at dispatch for every `Action`, refused or not, so a refused click still dropped the protection. **F** dispatch now hoists it for `RequestMagicSkillUse` only; `Action`, `AttackRequest` and `MoveToLocation` call it where Java does.
7. **M: an action id other than 0/1 was treated as a click.** Java's `default:` logs and sends `ActionFailed` (`:162-167`). **F** `action_id > 1` → `ActionFailed`. Same test.
8. **V: a taunted player could cancel the taunter.** `RequestTargetCanceld` answers `isLockedTarget()` with "Failed to remove enmity." (SM 563) and returns, keeping the target and the cast (`RequestTargetCanceld.java:49-53`). The port had no such check. **F** `LockedTarget` → `sm_ids::FAILED_TO_REMOVE_ENMITY` (no `ActionFailed`, as Java). Test `a_locked_target_cannot_be_cancelled`.
9. **M: Esc did not stop a launched cast.** Java calls `abortAllSkillCasters()` (`:62`), which aborts every caster without the `canAbortCast` gate. The port used `abort_cast`, which leaves a cast past its launch point running. **F** `skills::cast::abort_all_skill_casters`.
10. **M: `RequestTargetActionMenu` was not flood-gated.** `canPerformPlayerAction()` (`RequestTargetActionMenu.java:51-55`). **F** `exop::REQUEST_TARGET_ACTION_MENU` → `FloodAction::PlayerAction`. Java answers a flooded request with `ActionFailed`; the hoisted gate drops it silently, as for every other gated packet. Test `opcodes_map_to_the_java_call_sites` (extended).
11. **M: `RequestTargetActionMenu`'s scan skips doors and ground items.** Java walks every visible `WorldObject` (`:63-70`); the port walks creatures only. Left: a door is auto-attackable only during a siege, and an item never is, so the only difference is a siege door with the right id. Noted.
12. **V: `MyTargetSelected` coloured players and special NPCs wrongly.** `_color = target.isAutoAttackable(player) ? player.level - target.level : 0` (`MyTargetSelected.java:45`). The port wrote 0 for every player, and for NPCs read only the template's auto-attackable flag (no siege towers or guards, no `FriendlyNpc`). A flagged or karma player showed the wrong name colour in the target window. **F** `target_info` takes the viewer and uses `is_auto_attackable(world, viewer, target)` for players and NPCs. No new test.
13. **M: doors stay colour 0.** `Door.isAutoAttackable` during a siege would give the level gap. Left: door level is not modelled in `target_info`; the colour is cosmetic.

## 2. Attacking (`AttackRequest`, `Attack`, `Hit`)

Java `AttackRequest.java:55-140`, `serverpackets/Attack.java:45-125`, `Hit.java:35-60`, `Creature.java:1489` vs `game_loop/combat/intent.rs:32` `handle_attack_request`, `game_loop/combat/attack.rs:245`, `:324`, `:403` `roll_hit`, `network/server_packets/combat.rs:26` `hit_flags`, `:43` `attack`.

1. **V: attacking from a boat was not refused.** `isPlayable() && isInBoat()` → SM 1129 + `ActionFailed` (`AttackRequest.java:70-75`). **F** `fishing::in_boat` (made `pub(crate)`); `sm_ids::THIS_IS_NOT_ALLOWED_WHILE_RIDING_A_FERRY_OR_BOAT` added.
2. **M: the bot-report penalty did not block attacks.** `checkCondition(-1)` → SM 2485 + `ActionFailed` (`:77-89`). **F**
3. **M: no instance or hidden-player check.** `:114-124`. **F** as §1.4.
4. **M: `onActionRequest` before the checks.** `:126`. **F** as §1.6.
5. **V: the brooch-jewel shot effect was never shown.** `Attack` writes `_soulshotVisualSubstitute`, the active ruby's item id, else the active sapphire's, else 0 (`Attack.java:59-75`, `:123`). The port wrote 0. **F** `brooch_jewel::soulshot_visual_substitute`, passed to `server_packets::attack` for player attackers (and the door swing).
6. **V: the soulshot glow had the wrong grade above S.** `ssGrade = weapon.getItemGrade().ordinal()` (`Creature.java:1489`): `ItemGrade` folds S80/S84 into S (5) and R95/R99 into R (6). The port wrote `crystal_type.level()` (S80 6, R 8, …), so the client drew no or the wrong glow. **F** `crystal_type.plus()` → R 6, Event 0, otherwise `level()`, per hit and only when the shot was used.
7. **M: the BLOCKED flag was never set.** `Hit` adds `AttackType.BLOCKED` (0x02) when the target is HP-blocked or the shield roll succeeded (`Hit.java:58-60`). **F** `AttackHit.blocked` and `hit_flags`; a miss still writes only 0x01.
8. **M: clicking an unselected target attacks it at once.** Java's `if (getTarget() != target) target.onAction(player)` only selects (`:128-131`); the port selects and engages in one step (its documented deviation in `intent.rs`). Left: the client sends `Action` before `AttackRequest` on a normal click, so this path is reached only by a forced attack on an unselected target; flagged for the main agent.
9. **J: `updateActiveBroochJewel` loops `i > 0`, so a lone RUBY_LV1 is never the active ruby.** The port's `brooch_jewel` already walks every level. Left as the port has it.

## 3. Movement (`MoveToLocation`, `CannotMoveAnymore`, `StartRotating`, `FinishRotating`, `ValidatePosition`, `RequestStopMove`)

Java `MoveToLocation.java:60-210`, `CannotMoveAnymore.java:45-58`, `StartRotating.java:50-64`, `FinishRotating.java:48-62`, `ValidatePosition.java` vs `game_loop/space/position.rs:29` `handle_move_to_location`, `:524` (9900² check in `intention_move_to`), `:1026` `handle_cannot_move_anymore`, `:1076` `handle_start_rotating`, `:1101` `handle_finish_rotating`.

1. **M: a click on one's own spot did not stop the walk.** Target == origin is `stopMove(getLocation())` + `ActionFailed` (`MoveToLocation.java:94-99`): the walk ends and `StopMove` is broadcast. The port sent `ActionFailed` only and kept walking. **F** `stop_move_at(cur)`, `PathWait` cleared. Test `a_move_click_onto_the_origin_stops_the_walk_for_everyone`.
2. **M: a control-blocked player could click-move.** "Can't move if character is confused" (`:177-181`) → `ActionFailed`. **F** `abnormal::is_control_blocked`. Test `control_block_refuses_a_move_click`.
3. **M: the 9900-unit limit applied to AI moves.** Java checks it in `MoveToLocation` only (`:186`); the port checked it in `intention_move_to`, so scripted and follow moves over 9900 units were silently dropped too. **F** moved into the packet handler.
4. **M: `onActionRequest` timing.** Java calls it after a consumed admin tele mode (except zone point) and at the end of a normal move (`:141-205`). **F** as §1.6.
5. **M: `CannotMoveAnymore` from a standing player moved them.** `ARRIVED_BLOCKED` reaches `clientStopMoving`, which only acts while `isMoving()` (`CannotMoveAnymore.java:54-57`). The port always set the position from the packet and broadcast `StopMove`. **F** standing still → nothing (the cast intent is still cleared). Test `a_stuck_report_while_standing_still_places_nobody`.
6. **M: the turning player did not get their own `StartRotation`/`StopRotation`.** `player.broadcastPacket` includes self (`StartRotating.java:62`, `FinishRotating.java:60`). **F** `broadcast_including_self`. Test `a_keyboard_turn_commits_the_heading_and_is_broadcast` (extended).
7. **M: the port corrects the move target's Z by collision height.** Not in Java 368d1d560b0 (added with the geo engine work, commit 7680f6aba). Left: a geodata adaptation; flagged for the main agent.
8. **M: `ValidatePosition` clears the blink flag at once.** Java clears it after 100 ms; the port also re-runs zone revalidation. Left: no visible difference at tick resolution.
9. **M: a teleport sends one `ActionFailed`.** Java sends NORMAL and NORMAL_SECOND (`castingType` 0 and 1). Left: the port has one cast slot and no DoubleCast skill exists on the dist.

## 4. Casting (`RequestMagicSkillUse`, `RequestExMagicSkillUseGround`, `MagicSkillUse`)

Java `RequestMagicSkillUse.java:55-100`, `RequestExMagicSkillUseGround.java:55-90`, `serverpackets/MagicSkillUse.java:55-105` vs `game_loop/skills/cast/request.rs:30`, `:77`, `network/server_packets/skill.rs:16` `magic_skill_use`.

1. **V: a non-combat transform cast class skills.** "Do not cast non transform skills when transformed": `transform != null && !canUseWeaponStats() && !hasTransformSkill(skill)` → `ActionFailed` (`RequestMagicSkillUse.java:93-97`). **F** `TransformKind::weapon_overrides_base` (COMBAT, MODE_CHANGE) and `TransformGrantedSkills`. Test `a_non_combat_transform_refuses_class_skills`.
2. **M: a ground cast of an unknown skill stored the point and turned the caster.** `getSkillLevel(id) <= 0` → `ActionFailed` before `setCurrentSkillWorldPosition` and `setHeading` (`RequestExMagicSkillUseGround.java:64-80`). **F** `known_skill_level` and the skill template first. Test `an_unknown_ground_skill_stores_no_point`.
3. **V: `MagicSkillUse` never carried the ground point.** Java writes `getCurrentSkillWorldPosition()` for every player caster (`MagicSkillUse.java:59`, `:88-98`), and the point is never cleared, so every cast after a ground cast carries it (a Java quirk, kept). **F** `magic_skill_use(…, ground, …)` writes `1` + x, y, z; the six callers pass `GroundSkillTarget`. Test `magic_skill_use_writes_the_stored_ground_point`.
4. **M: `magic_skill_use_raw` (about 20 script and NPC sites) writes no ground point.** Left: player ground casts all go through `magic_skill_use`; the raw sites are NPC and scripted visuals.
5. **M: the `actionId` pair (`:103-104`) is always 0.** Java fills it for summon skills started by `RequestActionUse`, for the client's cooldown display. Left: the pet/summon action path is another agent's area this round.
6. **M: `onActionRequest` for `RequestMagicSkillUse` stays hoisted to dispatch.** Java reaches it inside `useMagic` after its own checks. Left: every refusal before it is silent and rare.

## 5. `Appearing` and `ChairSit`

Java `Appearing.java:45-56`, `SitStand.java:60-90`, `serverpackets/ChairSit.java:44-49` vs `game_loop/combat/death/restart.rs:702` `handle_appearing`, `game_loop/character/sit_stand.rs:121` `use_sit`.

1. **M: `Appearing` outside a teleport sent nothing.** `updateUserInfo()` runs whether or not `isTeleporting()` (`Appearing.java:55`). **F** `user_info_packet` to the client. Test `appearing_without_a_teleport_sends_user_info`.
2. **V: thrones could not be sat on.** `SitStand.useSit`: a standing player with a type-1 `StaticObject` targeted within 150 units gets `ChairSit(player, target.getId())`, sits, and the packet is broadcast with self included (`SitStand.java:68-74`; the sitter gets it twice). The port had no `ChairSit`. **F** opcode `CHAIR_SIT` 0xED, `server_packets::chair_sit`, the branch in `use_sit`. Test `sitting_with_a_throne_targeted_sends_chair_sit`.

## Compared and found matching

- Wire layouts and when they are sent: `MoveToLocation`, `MoveToPawn`, `StopMove`, `ValidateLocation`, `TeleportToLocation`, `TargetSelected`, `TargetUnselected`, `MyTargetSelected` (layout), `MagicSkillLaunched`, `MagicSkillCanceled`, `SetupGauge`, `FlyToLocation`, `AutoAttackStart`, `AutoAttackStop`, `ChangeMoveType`, `ChangeWaitType`, `SocialAction`, `StartRotation`, `StopRotation`, `ExRotation`, `DeleteObject`, `ActionFailed` (casting type 0), `ExMagicAttackInfo`, `ExTeleportToLocationActivate`.
- `Attack`'s header, hit list and the first-hit/extra-hits split.
- `RequestDispel`: the checks and the removal.
- `RequestStopMove`.
- `ValidatePosition`: the reconciliation branches (an earlier round's F278 J fix kept).
- `BypassUserCmd`: the dispatcher (the handlers themselves are other batches).
- `Action`: the GM shift-click branch, the locked-target check, the per-kind `onAction` branches.
- `RequestTargetActionMenu`: the first-match rule and `ActionFailed` when nothing matches.

## Not reached

- `Player.sendDamageMessage`'s EVADED `ExMagicAttackInfo` (player combat, another agent's area this round).
- `Npc` talk blocking (`notMoveUntil`, `NpcTalkBlockingTime`): inert at the dist value 0.
- The airship helm click (`Action` with the helm id, `ControllableAirShip`): no controllable airship spawns on this dist.
- `BypassUserCmd` handler bodies (`/loc`, `/time`, `/unstuck`, …).
- Outside this batch, noticed on the way: `RequestTargetActionMenu`'s refusals are silent where Java sends `ActionFailed`, the same for every hoisted flood gate (`flood.rs` module docs).
