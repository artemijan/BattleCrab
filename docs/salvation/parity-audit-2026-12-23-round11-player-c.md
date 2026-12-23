# Parity audit 11: `Player` lines 8000-12000 (core-model batch 7)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/model/actor/Player.java` lines 8000-12000, with the parts of `RequestMagicSkillUse`, `AdminHide`, `EnterWorld`'s GM startup, `AttackableAI.checkTarget`, `SkillList`, `SkillTreeData.isClanSkill` and `EnchantSkillGroupsData.isEnchantable` they call. Port = `crates/gameserver/src`: `game_loop/combat/pvp.rs`, `game_loop/combat/duel.rs`, `game_loop/skills/cast/request.rs`, `game_loop/skills/cast/reuse.rs`, `game_loop/space/observation.rs`, `game_loop/combat/death/restart.rs`, `game_loop/admin/mounts.rs`, `game_loop/admin/flags.rs`, `game_loop/helpers/send.rs`, `network/enter_world.rs`, `data/pledge_skill_tree.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise the reason it was left.

Line numbers on the port side are from before this pass. Nothing in this pass was compiled or run; the main agent builds and tests after the merge. The tests are in `game_loop/tests/player_part3_tests.rs`.

Skipped as compared before: `addSubClass`/`modifySubClass`/`setActiveClass` (parity-audit-2026-12-22 §A-F), `reviveRequest`/`reviveAnswer`/`doRevive` (parity-audit-2026-12-22-round2 §1), `setHero`, the henna family (parity-audit-2026-12-22-round2 §3, re-read: `removeHenna`'s fee and dye refund, `addHenna`'s premium slot, `getHennaEmptySlots` match).

## 1. Who may be hit without Ctrl (`isAutoAttackable`)

Java `Player.java:8847-9019` vs `game_loop/combat/pvp.rs:206` `is_player_auto_attackable`, which the click cursor, the melee and cast target checks, `MyTargetSelected`'s colour, `RelationChanged` and the monster AI's `checkTarget` all read.

1. **V: party, clan and alliance mates were open to attack once flagged or PK.** Java answers false for a party member (before the Olympiad and event arms), a clan member and an alliance member (after the arena arm, so arenas stay free-for-all). The port had none of the three and fell through to the karma/flag tail. **F** Test `party_clan_and_ally_mates_are_not_auto_attackable`.
2. **V: a declared clan war gave nothing.** Java opens the declaring clan to the clan it declared on (`DECLARATION`/`BLOOD_DECLARATION` with `war.getAttackerClanId() == clan.getId()`), besides MUTUAL; the port knew MUTUAL only. The academy-member exemption came with it. **F** Test `a_declared_war_opens_the_declarer_to_its_target`.
3. **V: every NPC treated a player as a monster would.** The port answered true for any NPC attacker. Java: a `FriendlyMob` never, a monster always, a siege `Defender` when the player's clan besieges the castle where the player stands, a town `Guard` a PK only (a flag is not enough), any other NPC a PK or flagged player. Through `AttackableAI.checkTarget`, a guard no longer keeps a lawful attacker as its target. **F** Test `guards_take_pks_only`. An NPC with no template still answers as a monster.
4. **M: a duelling opponent was not auto-attackable.** Java: a playable in the same running duel (the target still `DUELLING`) may be hit freely. **F** `duel::duelling_each_other`. No new test.
5. **M: a player on an event.** Java answers by team (`getTeam() != attacker.getTeam()`) for any attacker once the target is on an event; the port had no arm. **F** No new test. Left: `isOnSoloEvent`, which no ported event sets.
6. **M: invisible or `UNTARGETABLE` players, and one's own summons.** Java refuses both first; the port did not. **F** **J** Java's servitor test is `attacker.hasServitor(attacker.getObjectId())`, never true; the port refuses the target's own servitors, as `attacker == _pet` shows is meant.
7. **M: the siege arms.** The port returned true as soon as both stood in the same running siege, before the clan and alliance checks; Java's "both in PvP and both in a siege zone" yes comes after them, and the defender/attacker side rule reads the siege where the target stands, wherever the attacker is. **F** The arena arm is now Java's `PVP && !(both SIEGE)` on the full PvP test (arena or running siege). Summon attackers answer through their owner where Java's `attacker.asPlayer()` does.
8. Left: `wantsPeace` (never set at this revision) and the faction system's good/evil arms (off on the dist, no port).

## 2. Casting (`useMagic`)

Java `Player.java:9035-9252`, `RequestMagicSkillUse.runImpl` vs `game_loop/skills/cast/request.rs:183` `use_magic_on`, `game_loop/skills/cast/reuse.rs:15` `check_skill_reuse`.

1. **V: every refused reuse named the time left.** Java sends the remaining-time line only for Focus Shield (10020) and Raise Shield (10021), and not while Final Ultimate Defense (10017) is on; every other skill gets a bare `ActionFailed` (the client shows its own reuse note). The condition is written that way on purpose (it has been since 2020), so it is kept. The port also split h/m/s from SM 48 at a 3 s total reuse; Java splits on "a reuse timestamp runs" (h/m/s) against a bare `disableSkill` lock (SM 48). **F** Test `reuse_line_only_for_the_shield_skills`; three older tests (`skills_tests/cast.rs`, `skills_tests/reuse.rs` ×2) now expect the bare `ActionFailed`.
2. **V: observers could cast.** `if (_observerMode)`: "Observers cannot participate." and `ActionFailed`, for the Broadcasting Tower and the Olympiad spectator alike. **F** Test `an_observer_cannot_cast`.
3. **M: the reuse gate sat after the chair and the toggle branch.** Java checks `isSkillDisabled` before both: a seated player whose skill is cooling hears nothing about the chair, and a toggle on reuse cannot be switched off. **F**
4. **M: switching a toggle off skipped the chain-skill withdrawal and the fishing refusal.** At this revision `RequestMagicSkillUse` hands every click to `useMagic`, which runs the alter-skill clear and the fishing check before the toggle branch. **F**
5. **M: a mounted player could switch toggles on.** "players mounted on pets cannot use any toggle skills". **F**
6. **M: casting while faking death.** Java refuses after the toggle reset (`isFakeDeath()`, "do not check this before TOGGLE reset"). **F**
7. **M: a failed condition dropped the skill's next action.** "Upon failed conditions, next action is called": with `nextAction="ATTACK"` and an auto-attackable target the player starts attacking it. **F** Left: the CAST next action, which in Java re-enters the cast intention past the condition that just failed.
8. Left: `getAttachedSkill` (the stance-attached elemental skills), double-cast queueing (`DOUBLE_CAST`), and the "do not queue skill if called by an item" rule (item skills do not come through this path here).

## 3. Duels (`canDuel`)

Java `Player.java:10162-10219` vs `game_loop/combat/duel.rs:169` `can_duel`.

1. **V: half the refusals were missing.** Java also refuses a jailed player (as "engaged in battle"), one faking death, one in the Olympiad or signed up for an event, one holding a cursed weapon ("chaotic or purple state"), one mounted or aboard a boat ("riding a boat, fenrir, or strider"), and one standing in a PvP, peace or running siege zone ("in an area where duel is not allowed"). **F** three `sm_ids` added (2020, 2023, 2027, checked against `SystemMessageId`). Test `can_duel_refuses_jail_cursed_weapons_and_mounts`.
2. **M: the half-HP/MP test used real division.** `getCurrentHp() < getMaxHp() / 2` divides the int maximum. **F**

## 4. Observer mode (`enterObserverMode`, `leaveObserverMode`, `setObserving`)

Java `Player.java:9778-9886` vs `game_loop/space/observation.rs:168` `enter_observer_mode`, `:191` `handle_observer_return`.

1. **V: a Broadcasting Tower spectator stayed visible, targetable and mortal.** `setObserving(true)` drops the target and sets invulnerable and invisible; `enterObserverMode` first stops `HIDE` effects. `leaveObserverMode` clears both flags again for a non-GM. The port set none of it (the Olympiad spectator already did). **F** No new test. Left: `setBlockActions(true)`; the observer gates on `Action` and `useMagic` cover what it blocks.

## 5. Mounts, teleports and the GM's entry (`setMount`, `onTeleported`, `setHiding`, `onPlayerEnter`)

1. **M: a noble on a strider did not get Strider Siege Assault.** `setMount`'s STRIDER arm: `addSkill(STRIDER_SIEGE_ASSAULT, false)` when `_nobleLevel > 0`. **F** `game_loop/admin/mounts.rs` `mount_at_level`. **J** Java's `dismount` removes Wyvern Breath, which nothing grants; the port removes the siege assault there instead, which otherwise stayed until logout. Test `a_noble_on_a_strider_gets_siege_assault_for_the_ride`.
2. **V: a movie started during a teleport never played.** `playMovie` holds the packet back while teleporting and `onTeleported` sends `ExStartScenePlayer` for the held movie; the port's `on_teleported` had no such step. **F** `game_loop/combat/death/restart.rs` `on_teleported`. No new test.
3. **M: `//hide` and the builder startup hid only.** `setHiding` sets silence, invulnerability and invisibility together. **F** `admin_hide`, `apply_gm_startup`. Left: `AdminHide`'s `on`/`off` argument (the port toggles).
4. **M: a GM entering in a special mode was not told.** `onPlayerEnter`: "Entering world in Invulnerable/Invisible/Silence mode." unless `GMStartupBuilderHide`. **F** No new test.
5. Left: `onTeleported`'s `AirShip.sendInfo` for a passenger, and `teleToLocation`'s flying-mount z clamp, which Java follows with a second teleport to the original point, undoing it.

## 6. The skill list (`sendSkillList`)

Java `Player.java:10283-10316`, `SkillList.writeImpl` vs `network/enter_world.rs:316` `skill_list`, `game_loop/helpers/send.rs:111`.

1. **V: the enchant button flag was always 0.** `CanEnchant` is `skill.isEnchantable()`: the skill has an enchant route. **F**
2. **M: clan skills were never shown disabled.** `isDisabled = skill.isClanSkill() && clan reputation < 0`. **F** `PledgeSkillTreeData::is_clan_skill`. No new test for 1-2.
3. Left: `getDisplayId`/`getDisplayLevel` (the port's skill model has no display ids) and the 300 ms debounce.

## Compared and found matching

- `addSkill`/`removeSkill` bookkeeping: the dual-class skill variable, the shortcut sweep (transform skills 3080-3259 kept, skipped while transformed or holding a cursed weapon); `restoreSkills`' ability-skill count check; `restoreDualSkills`.
- `restoreItemReuse` (F135's group packets at enter-world), `canLogout` (the subclass lock left, as documented), `validateItemManipulation`, `isInBoat`/`isInAirShip`/`isInShuttle`/`setVehicle`.
- Auto shots: `rechargeShots`, `disableAutoShot`, `disableAutoShotsAll`; `updateActiveBroochJewel` (**J** Java's loop stops at index 1, so Ruby Lv1 is never the active ruby; the port includes it).
- The water task (`startWaterTask`'s breath gauge, `stopWaterTask`, `checkWaterState`), `onActionRequest` (spawn and teleport protection; the two kept summon-restore deviations), `onTeleported`'s other steps (watchdog, tamed beasts, summons, `checkItemRestriction`, teleport protection, auto-play stop), `stopCubicsByOthers`, `enterOlympiadObserverMode`/`leaveOlympiadObserverMode`.

## Not reached

- `restoreEffects` (the buff half and its `disableSkill` for short remaining reuses).
- The HTML action cache (`addHtmlAction`, `validateHtmlAction`): the port's bypass router has no counterpart.
- `isBlocking`/`isBlocked` and the refusal toggles (read by the chat and trade paths), `setTeam`'s summon status broadcast, `sendStorageMaxCount`'s debounce, `startWarnUserTakeBreak`, `stopRentPet` (no callers at this revision).
