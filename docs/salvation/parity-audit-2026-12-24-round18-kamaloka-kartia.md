# Parity audit 18: Kamaloka and Kartia (scripts batch 3)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `dist/game/data/scripts/`: `ai/others/Incarnation.java`, `instances/Kamaloka/Kamaloka.java`, `instances/NightmareKamaloka/NightmareKamaloka.java`, `instances/KartiasLabyrinth/{KartiasLabyrinth,KartiaBoss,KartiaSupportTroop,KartiaHelperAdolph,KartiaHelperBarton,KartiaHelperElise,KartiaHelperEliyah,KartiaHelperGuardian,KartiaHelperHayuk}.java`. Datapack: `instances/Kamaloka/Kamaloka*.xml` (19), `instances/NightmareKamaloka.xml`, `instances/KartiasLabyrinth/KartiasLabyrinth{85,90,95}{solo,group}.xml`, `InstanceNames.xml`, the NPC templates 19220–19255, 25882–25884, 13302–13457. Java core consulted: `Doppelganger`, `DoppelgangerAI`, `Creature.onHitTarget`, `SkillCaster.finishSkill`, `Party.broadcastToPartyMembers`.
Port = `crates/gameserver/src`: `scripts/{kamaloka,nightmare_kamaloka,kartias_labyrinth,kartia_helpers}.rs`, `game_loop/npc/doppelganger.rs`, `model/components/summons.rs`, the hooks in `game_loop/combat/attack.rs` and `game_loop/skills/cast/lifecycle.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" with the reason.

The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round18_kamaloka_kartia_tests.rs`. None of the twelve units was found unported.

## 1. Incarnation (`ai/others/Incarnation`)

Java registers on the spawn of the nine Incarnation ids (Clone Attack 10532's clones, `Doppelganger` type) and hangs two listeners on the summoner: `ON_CREATURE_ATTACK` (each landed blow, `Creature.onHitTarget`) and `ON_CREATURE_SKILL_FINISH_CAST`. Both call `onOffense`: unless the target is the summoner, the clone runs and takes `ATTACK` intention on the target (`DoppelgangerAI.thinkAttack`: `maybeMoveToPawn` within the physical attack range, then `doAutoAttack`; a lost or dead target goes back to ACTIVE, which for a clone is FOLLOW of the summoner).

1. **V: the clones never took up the summoner's next target.** The port's clone kept following its summoner and swinging only at the skill's own target (the attack task), so once the summoner moved on to another monster the clones stood idle beside it. **F**: `doppelganger::on_summoner_offense`, called after a landed auto-attack hit and at the cast's `OnCreatureSkillFinishCast` point. The clone gets `hunting = Some(target)`, its follow of the summoner stops, it runs, and it thinks at once. Each clone tick, `hunt` moves it to a random point within its attack range of the prey (`DoppelgangerAI.moveToPawn`) or swings. A dead or lost prey sends it back to following the summoner. The attack task's own target is kept, as in Java. Test `incarnations_take_up_the_summoners_target`.
2. **M, J: any finished skill counted.** Java's skill listener fires for buffs too, so a buff on a party member sent the clones at him. **F** (J, fixed): the cast hook passes offensive (`is_bad`) skills only.
3. **M: the follow during ATTACK.** Java's `setIntention(ATTACK)` leaves a running follow alone, so the follow task and `thinkAttack` would pull against each other. Here the follow stops while hunting.

## 2. Kamaloka (`instances/Kamaloka/Kamaloka`, 19 templates)

All 19 rows compared value for value: `TEMPLATE_IDS`, `LEVEL`, `DURATION`, `MAX_PARTY_SIZE`, `TELEPORTS`, `BOSS`, the eight labyrinths' first-room (shaman/minion, 5699 by level), second-room (5700), miniboss (5701, the 83 one at its own spot) and teleporter rows, the nine and five spawn points (and the level-83 sets), the six captains, the newbie-buff whitelist, the 25 s first-room respawn, `STEALTH_SHAMAN`. All matching.

1. Compared and matching: `checkPartyConditions` in order (party, leader, size, then per member level ±5, 1000 within the leader in 3D, a lock on any instance of the same client name; `InstanceNames.xml` gives the halls one name and the labyrinths another), `removeBuffs` (all but stay-after-death and the whitelist, player only), the duration override of the XML's 45 min, the shaman at a random point, the respawning minions, the second room count, the boss weakenings (`applyEffects(boss, boss)`), the boss's lock for every allowed player with `INSTANT_ZONE_S1_S_ENTRY_HAS_BEEN_RESTRICTED`, the escape teleporter (leader only, allowed, ejects the party members inside) and its two first-talk pages, the captain pages.
2. Kept (already in the module header): re-entry through the captain (Java looks at the instance the player stands in, so its branch could not run), the lock to the next 06:30 (Java's `>= RESET_HOUR` rolled to tomorrow between 06:00 and 06:29), the bare `Script Kamaloka` bypass on the teleporter page.
3. Left: a first-room minion killed by no player (another NPC, a DoT with no owner) is not brought back by the port's `onKill`-driven timer, where Java's `Spawn` respawns it anyway. Edge only: nothing in the room fights the minions.

## 3. Nightmare Kamaloka (`instances/NightmareKamaloka`)

1. **M: the re-entry notice went to the locked member too.** Java sends `C1_MAY_NOT_RE_ENTER_YET` with `party.broadcastToPartyMembers(member, msg)`, which skips `member`; the port told the whole party. **F**. Test `nightmare_kamaloka_names_the_locked_member_to_the_others`.
2. Compared and matching: leader, command channel, the 1000 distance with its plain message, the GM alone, the template's conditions (party, leader, 2–7, level 99, distance), `SPAWN_BOSSES` 10 s after the invisible NPC, the boss-to-door map and the Dark Rider's finish, the ON_FINISH 06:30 lock. Kept: F247 (a member who left comes back by himself); the Dark Rider's 16574 stays commented out as in Java.

## 4. Kartia's Labyrinth (`KartiasLabyrinth`, `KartiaBoss`)

Compared against all six templates (205–210): parameters (doors, helper ids, routes, the five locations), conditions, the ON_FINISH lock, every spawn group.

1. Compared and matching: the Researcher's pages and six requests, Adolph's messenger choice (`HELPERS` spawned, the messenger's helper removed, `TELEPORT_PLAYER` after 3 s, status 1), the prisoners' poison by level and hold, the party's `CALL_PROGRESS` at 2.5 s, room 1's waves (30 s or 5 s after cleared, `MONITOR_WAVE` every 3 s, 8 s between stages, the solo Life Plunderer and its 3 min, the party's `CONTINUE_AFTER_KILL` on the stage-5 Watchman), the prisoners' escape and count, room 2 (`BOSS_KILL_OPEN_DOOR`, second door, status 2/3), the detection zones' 20 s and 10 s timers, room 3's 36 s stages and the support troops at its start, the boss's waking (solo silent, party with the shout), the solo exp/SP rewards (base + `getRandom(rand)`), `onSpawn` (Boz energy display effect, monsters and bosses untargetable and invulnerable, boss stone), `onCreatureSee` within the 450 aggro range, the mirror's `BURNING_BLOOD` below 10%, the boss's 20 s taunt while targetable and its death line.
2. **V: the party bosses called minions.** `KartiaBoss.spawnMinions` picks the guard and watchman ids from the boss's `cartia_level` and `party_type` parameters. Only the solo bosses (19253–19255) carry them, so Java's party Zellaka, Pelline and Kalios (25882–25884) call no one at 75/50/25%. The port picked the ids from the boss's id and gave the party bosses their party minions. This is datapack data, so it is kept as written. **F**: the port now reads the two parameters. Test `the_party_boss_calls_no_one`; the solo case stays `the_boss_calls_for_help`.
3. Kept (F214, in the module header): the monsters' see-wake (Java asks for a script value nothing sets), per-world timer keys, the leftover `MONITOR_WAVE`, the mirror's despawn, the party's last room-1 wave moving and stage-5 room-3 group, the room-1 Watchman reopening the third door, the late-comer teleport zones, the quest credit for helper kills.
4. Left (as before): the Watchman fleeing at half HP (`BOSS_CAN_ESCAPE` is never true in Java), and the walk after a route's end.

## 5. Kartia helpers and support troops

`KartiaHelper{Adolph,Barton,Hayuk,Eliyah,Elise,Guardian}` and `KartiaSupportTroop` vs `scripts/instances/kartia_helpers.rs` (one script for all seven).

1. Compared and matching: the 3 s `CHECK_ACTION` and 6 s `USE_SKILL` timers from status 1 (here the `start` event), keep-up (300 run, 600 teleport to +50 z, ±100 or the spirits' ±50), Adolph's own hunt within 500 (not mirrors, not friends, targetable, in sight), the others joining Adolph's fight and the spirits Eliyah's target, the skill tables and their lines (`getRandom(n + 1)`, 0 and 1 for the first skill), the 25% MP gate, Adolph's Final Ultimate Defense below 50% HP, his aggression aura's 10000 hate on monsters within 300, the attacked reply (and Adolph's hate skill), Elise's heal choice (several below 80%: Progressive Heal and 20% each; one: Radiant Heal; none: Recharge below 50% MP), Adolph's death destroying the instance, Eliyah's taking his spirits with him, the troop's two lines and 1 s target check.
2. Kept: helpers look their leaders up rather than learn them from `onCreatureSee` within 200; the spirits are started by Eliyah's own start (F214).
3. **M, J (already so in the port): the support troop switched targets every second.** Java's `CHECK_TARGET` runs on `!isInCombat() || !isAttackingNow() || target == null`, which is true between any two swings. So the troop kept picking a new random monster. The port looks only when it has no prey. Recorded here; no change.
4. Left, M: Elise skips a friend at 1% HP or less (`percent > 1`) in Java. The port skips only the dead, which is what the floor is for.

## Left

- Kamaloka: a first-room minion killed by no player is not respawned (§2.3).
- Kartia: the Watchman's flight at half HP and the walk after a route's end (§4.4, unchanged).
- Kartia helpers: Elise's 1% floor is "dead" here (§5.4).
- Not in this batch: Q497 and the other Kartia dailies (`kartia_incarnations.rs`) remain on the backlog for the quest audit.
