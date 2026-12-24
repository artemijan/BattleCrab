# Parity audit 20: the Balthus Knights (scripts batch 12)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation/dist/game/data/scripts/`: `ai/others/BalthusKnights/Helper/*` (the sixteen companions, `BalthusKnights`, `TartiFriend`), `ai/others/BalthusKnights/Monsters/{BalthusAntharas,GemDragon}`, `ai/others/BalthusKnights/Npcs/{StigMach,Tarti}`, `instances/BalthusKnights/{AntharasNest,FaeronVillage/FaeronVillage,PowerOf*/PowerOf*}.java`, with `quests/Q10555_ChargeAtAntharas` and `instances/BalthusKnight/AntharasNest.xml` where they lean on them. Port = `crates/gameserver/src/scripts/{antharas_nest,tarti_friend,hatchling_nests,balthus_npcs,balthus_powers}.rs`, `config/balthus_knights.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" with the reason.

The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round20_balthus_knights_tests.rs`. `balthus_knights_tests.rs`' `knight`, `inside` and `Rx` are now `pub(super)` for them.

Most of Java's companion code runs on `ThreadPool` tasks and static flags; the port folds it into per-NPC script timers (`FIGHT`, `TALK`, `BLESS`, `HEAL`, `KNIGHT`) and per-instance params. The F253 pass made the folk companions actually fight (Java gives the order through `addAttackDesire`, which does not move folk); this pass keeps that reading.

## 1. Antharas' Nest and Balthus Antharas

Java `AntharasNest.java`, `BalthusAntharas.java` vs `antharas_nest.rs` `on_event`, `start_antharas`, `scene`, `transform`, `on_skill_see`.

1. Compared and matching: `enterInstance` (quest started, cond 1, `BALTHUS_PHASE` 2, the gem dragon count reset), the first gem dragon at one of the two spots, the next 4 s after a kill while the status is 1, `startAntharasProgress` (bombers and cyclones beside every young, Stig's two lines, the burst, the knights gone, Antharas after 1 + 7 s and his run to `middlePointRoom` 4 s on, the banner, the friends at 11 s, Stig's line at 12 s), both waves (60 s, then 4 / 4 / 30 / 2 s, 10 s between them, the +20 / +35 knight offsets), the change of shape (abort the player's cast and target, the invisible NPC, the movie, status 4, the banner at 8 s, the other shape at 13 s, Herphah's group at 14 s), wave 3's talk and its loop back to the fourth line, the breath (a fifth of the max HP; at half or less the end in 5 s and the talk cancelled, else the bombers in 5 s), `p_EndTask` and the calls (status 5, cond 15).
2. **M: the call to arms came without the quest.** `p_DragonWeaponNoteTask1` shows "<friend> is calling" and sets the step only when 10555 is started; `p_CallHerphahTask` sets cond 15 only then too. The port did both for anybody. **F** `call_to_arms` and `set_step` ask for the started quest.
3. **J: `p_DragonWeaponNoteTask1` falls through into `p_Wave3Task1`** (no `break`), so Stig says "Herphah, I didn't know you'd come" twice and wave 3's chain restarts a second after it began. The port runs the call and the talk apart (J, fixed, already so; now documented).
4. **J: the bombers never came.** `onSkillSee` arms `p_BomberTask1` with no player, and `onTimerEvent` returns at once for a null player; `p_BomberTask2` arms `p_BomberTask3` the same way. The port sends, runs and bursts them (J, fixed in F253; now documented). `p_BomberTask2` walks `forEachVisibleObject(bomber, Npc.class, …)`, so its `isPlayable()` arm can never match; the port lets a bomber pick a player too, as the condition means.
5. Compared and matching: Herphah's page at status 5 (cond 16, the weapons taken and the world finished 5 s later). **M:** Java schedules that only for a started quest; the port did it always. **F**.
6. The other shape killed without the breath ends the fight, and a weapon carried out of the nest is taken (F253, unchanged).

## 2. The companions

Java `Helper/*/*.java` vs `antharas_nest.rs` `FRIENDS`, `helper`, `fight`, `tend`, `keep_off`.

1. Compared and matching: the ten friends' classes, steps, calls, voices and four lines (all forty NpcStringIds checked against `NpcStringId.java`), their pages, the talk every 15 s for the friend of the player's class, Takhun's Ensemble Melody and Elena's Salvation 2 s in, the hidden ones (Kayleen, Elias, Ultrian untargetable once they start), the wounded friend of the player's class at 171771 190975 and the others gone 5 s after the change, Ultrian's 61 / 61 spell ladder, Narita's one spell, Elias' three, Herphah's group (Herphah, Fellow, Rash at 1 s, Ateld and Paulia at 15 s; Ateld untargetable and keeping 200–300 off), Stig's fight from 18 s after Antharas came.
2. **M: Tariah's Steel Mind.** Java: in the spell third, Gravity Hit at the dragon two times in three, else Steel Mind on herself. The port picked the two evenly and walked Tariah up to the dragon before Steel Mind. **F** two in three Gravity Hit, Steel Mind cast where she stands. Test `tariah_steels_herself_where_she_stands`.
3. **M: Stig's and Herphah's spell weights.** Both cast their first spell (Chain Hydra, Power Bomber) one time in three of the spell third and the second the other two; the port picked evenly. **F** (`STIG_SPELLS`, `HERPHAH_SPELLS`).
4. **M: the melee friends' first blow.** Roien, Brome, Mion and Tariah start their check task 3 s after they appear (it attacks or casts at once); the port started them at 7 s. **F** `first: 3000`.
5. **M: Elena did not heal while she followed.** Java's follow task (every 1 s) and heal task (5 s in, then every 1 s) are apart; the port's one clock skipped the heal on any second she moved, and began it at 1 s. **F** `HEAL` on its own clock from 5 s.
6. **M: the casters' and archers' opening.** Kayleen and Elias attack at 14 s and start casting at 17 s; Ultrian and Narita attack at 7 s and cast from 11 s. The port starts their one clock at 14 s / 7 s and casts from the first tick. Left: a few seconds of opening, no state differs.
7. **J: static flags across worlds.** `StigMachFriend._firstAttacked`, `TartiFriend._firstAttacked` / `_firstAntharasTalk` are static, so one nest's state spoke for every other. The port keeps them per instance (J, fixed, already so).
8. **M: Stig does not fight back the gem dragons.** `onCreatureAttacked` (status 1) sets Stig on his attacker. Left: Stig hits for 601 against a gem dragon's 1,618 HP; the next dragon comes, and the quest counts, only when the player kills it, so a Stig who fought back would stall the charge. His line on the first blow is kept.

## 3. The Balthus Knights

Java `Helper/BalthusKnights/BalthusKnights.java` vs `antharas_nest.rs` `on_instance_enter`, `beside`, `hold_back`.

1. Compared and matching: invulnerable, a gem dragon or a hatchling (one in two) beside each of the fourteen at status 0, the wave knights invulnerable.
2. **J/V: the knights stood by.** Two seconds in, each knight should take up a young dragon within 200 (status 0) or 60 (status 3) — `addDamageHate` through `npc.asAttackable()`, which on a folk knight is null, so the task dies and they never move. **F** (J, fixed) `hold_back`: 2 s after appearing a knight picks a living young in range and strikes it every 3 s while it lives, then stands. Their blows are 1 physical, so no young falls to them. Test `the_knights_hold_back_the_young_dragons`.

## 4. Tarti

Java `TartiFriend.java`, `Npcs/Tarti/Tarti.java` vs `tarti_friend.rs`, `balthus_npcs.rs`.

1. Compared and matching: the page, invulnerable, following the player (200 / 800, −10..50 by −100..100), the talk in the nest (three lines) and the cage (two), the fight against Antharas from 18 s and against the other shape from 13 s with "I didn't know that Antharas could polymorph" once, Hydro Attack.
2. **J: Tarti never answered a blow at a young dragon.** `onCreatureDamageReceived` is never registered (no annotation, no `setCreatureDamageReceivedId`). The port runs it on the young dragons' damage (J, fixed in F253; now documented), outside status 3 in the nest, with "I'll protect you!" once per gem dragon.
3. Camp Tarti (34359): the paperdoll loop overwrote its answer per slot and sent the hint once per worn piece; the port answers on any worn piece (J, fixed in F253). `onAggroRangeEnter` on a folk NPC never fires; the port gives the worry on sight in phase 1 (J, fixed in F253).

## 5. Gem dragons

Java `GemDragon.java` vs `antharas_nest.rs` `send_gem_dragon`, `on_kill`, and `hatchling_nests.rs` `HatchlingCage::on_damage_received`.

1. Compared and matching: the nest's gem dragon hating Stig and going for him at status 1, the next one 4 s after a kill.
2. **M: the cage's yoke ignored the quest.** `onCreatureDamageReceived` terminates a plain blow and halves the dragon on a skill only while 10553 is on cond 3; the "use a skill" word (`onAttack`) comes on any plain blow at a yoked dragon. The port held the yoke for anybody. **F** the yoke and halving only on cond 3, the word always. Test `the_yoke_holds_only_on_the_third_step`.
3. **M: the cage's damage handler with a servitor's blow.** Java's `event.getAttacker().asPlayer()` on a summon is null and throws. The port answers for the player only (J, fixed, unchanged).

## 6. Camp NPCs, the halls of the powers, Faeron Village

Java `Npcs/StigMach/StigMach.java`, `PowerOf*/PowerOf*.java`, `FaeronVillage/FaeronVillage.java` vs `balthus_npcs.rs`, `balthus_powers.rs`.

1. Compared and matching: Stig's two pages by phase and the knight-member cast on `-10552/1`; all eight halls (templates 272–279, the master's id, each race's page, the selection pages the human and orc dummies open, `enterInstance` on a started 10556) and Faeron Village (template 280, Serenia's page by class 190 / 191, `enterInstance` on a started 10557). This settles the round-6 backlog item "PowerOf* halls and Faeron Village not compared".
2. `config/balthus_knights.rs`: `BalthusKnightsEnabled` / `BalthusKnightsLevel` and their defaults match `BalthusKnights.ini`.

## Behaviour changes other tests may see

- The nest's knights now walk to a young dragon beside them and strike it (for 1) from 2 s in; the young may turn on them.
- Roien, Brome, Mion and Tariah start fighting 4 s earlier.
- The call to arms and conds 15 / 16 need 10555 started.

## Left

- **M** The casters' and archers' opening seconds (Kayleen, Elias, Ultrian, Narita) fold the attack-then-cast start into one clock — §2.6.
- **M** Stig does not fight back the gem dragons in status 1 (he would kill them himself and stall the charge) — §2.8.
