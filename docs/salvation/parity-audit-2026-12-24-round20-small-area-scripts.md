# Parity audit 20: small area scripts with their own file (scripts batch 14)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `dist/game/data/scripts/ai/areas/`: `Aden/Ruine/Ruine`, `BeastFarm/{BabyPets,BeastFarm,ImprovedBabyPets,Tunatun/Tunatun}`, `CrumaTower/{Alarm/Alarm,CrumaTower}`, `DenOfEvil/{FrightenedRagnaOrc,RagnaOrcCommander,RagnaOrcHero,RagnaOrcSeer}`, `EnchantedValley/Celestiel/Celestiel`, `FaeronVillage/RemembranceTower/RemembranceTower`, `FairySettlement/LargeCocoon/LargeCocoon`, `ForestOfTheDead/EilhalderVonHellmann`, `ForgeOfTheGods/{ForgeOfTheGods,Rooney}`, `FrozenLabyrinth/FrozenLabyrinth`, `GardenOfGenesis/{Apherus/Apherus,ApherusLookout/ApherusLookout,Statues/Statues}`, `GardenOfSpirits/{Belas/Belas,Dinford/Dinford}`, `GuillotineFortress/{GuillotineFortress,Spirit}`, `HotSprings/HotSprings`, `HuntersVillage/Merlot/Merlot`, `KeucereusAllianceBase/{Lekon/Lekon,Nottingale/Nottingale}`, `PaganTemple/{PaganKeys,PaganTeleporters/PaganTeleporters}`, `Parnassus/Fioren/Fioren`, `PlainsOfDion/PlainsOfDion`, `TowerOfInsolence/ToIVortex/ToIVortex`, `TownOfGiran/Alexandria/Alexandria`, `TownOfGoddard/Cerenas/Cerenas` (36 files), with `Npc.dropItem`, `Npc.broadcastSay`, `World.forEachVisibleObjectInRange`, `Quest.takeAllItems` and `TamedBeast` where they lean on them. Port = `crates/gameserver/src`: `scripts/{ruine,baby_pets,beast_farm,tunatun,cruma_alarm,den_of_evil,celestiel,remembrance_tower,large_cocoon,forge_of_the_gods,frozen_labyrinth,apherus,statues,belas,dinford,guillotine_fortress,hot_springs,merlot,lekon,nottingale,pagan_keys,pagan_teleporters,fioren,plains_of_dion,alexandria,cerenas,misc_npcs}.rs`, `game_loop/npc/area.rs` (Eilhalder), `game_loop/servitor/ai.rs` (the pets' cast order).
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" and the reason.

The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round20_small_area_scripts_tests.rs`.

## 1. Page NPCs of the 12-22 census

Java `Ruine`, `Celestiel`, `RemembranceTower`, `Belas`, `Dinford`, `Merlot`, `Fioren`, `Cerenas`, `Alexandria`, `Lekon`, `Nottingale`, `Tunatun` vs their port files.

1. **J: Alexandria always gave the common agathion.** Java walks the table with `(chance >= chance2) && (chance2 < chance3)`; the first entry always passes (chance2 is 0), so every trade gave 10321/10315 with its elixir. The port already drew by the listed chances; **F** (J, fixed) marked in the code. Test `alexandria_draws_by_the_listed_chances`.
2. Compared and matching: Ruine's level gates and two teleports; Celestiel's faction-2 gate and its voice roll; Remembrance Tower's emitter and 3 s timer (its missing `addStartNpc`/`addTalkId` only feed the quest list, which drops id -1 scripts); Belas' marks; Dinford's pages, voices and the two multisells; Merlot's coin, the 14 M SP and the level-99 raid door; Fioren's movie; Cerenas' tiara after 10369; Alexandria's all-or-nothing `takeAllItems`; Lekon's clan level, licence and Energy Star Stones; Nottingale's airship branch, the 10273 fallback and the seven radar marks; Tunatun's whip.

## 2. Tower of Insolence vortex

Java `ToIVortex` vs `scripts/ai/others/misc_npcs.rs` `ToIVortex`.

1. **V: the vortex took the wrong stones at ten times the price.** Java's floors eat the Green, Blue and Red Dimensional Stones (4401–4403) and Keplon, Euclie and Pithgon sell one for 10,000 adena (their pages say so). The port used the stones' shards (4404–4406), which nobody buys from these NPCs, at 100,000 adena: a player with real stones was refused every ride. **F**; the two existing `others_scripts_tests` vortex tests carried the wrong ids and price and are corrected. Test `toi_vortex_runs_on_dimensional_stones_at_ten_thousand`.
2. **M: the ride landed on the exact point.** `teleToLocation(loc, true)` scatters within the teleport offset. **F** (`teleport_scattered`).

## 3. Beast Farm

Java `BeastFarm`, `BabyPets`, `ImprovedBabyPets`, `Tunatun` vs `scripts/{beast_farm,baby_pets,tunatun}.rs`.

1. **M: a refused heal was announced.** `BabyPets.castHeal` sends "Your pet uses …" only after `SkillCaster.checkUseConditions` passes; the port sent it after every attempt, so when both rolls of a tick fired the second (refused: the pet was already casting) was announced too. **F**.
2. **M: the baby pets never walked to a far owner.** Both scripts cast through `setIntention(CAST)`, which walks up to an owner out of reach; the port cast in place or not at all. The improved pets also refused any owner beyond cast range, where Java refuses only when the pet is on Hold (`!previousFollowStatus && !isInsideRadius3D`). **F** `servitor::summon_cast_intention` (in reach: cast now; else keep the order and walk, the path `summon_cast_think` already drives) and `servitor::summon_follows`; `npc::cast::check_use_conditions` is now `pub(crate)` for the scripts' own check.
3. **M: the improved pets' heal choice.** Java branches on `heal_type` 1 and 0 only and casts on a target type of 0–2 only; the port treated every other value as type 0 and owner. **F** (no datapack row uses another value).
4. Compared and matching: the growth table, the special-spice rolls, the stage-2 tame chance, the first-feeder lock, the spit-out drop and the tamed beast's spawn (F23, a raised animal keeping its raiser, stays fixed); `getRandomEntry(TAMED_BEAST_DATA)` is drawn but neither the name (no server-side name on 18869–18872) nor the skills (`castBeastSkills` is never called) show; BabyPets' heal levels and rolls.

## 4. Cruma Tower

Java `CrumaTower`, `Alarm` vs `scripts/ai/areas/cruma_tower/cruma_alarm.rs`.

1. **V: `CrumaTower` was not ported** (the census put it in `cruma_alarm.rs`, which held only the alarm). Carsus never pointed at the elevator. **F** `CrumaTower`: on spawn a 15 s timer that says `YOU_CAN_GO_TO_UNDERGROUND_LV_3…` and re-arms. Test `carsus_points_at_the_elevator`.
2. **M: the teleport devices' damage listener.** **F** ported as written: a struck device sends its attacker to its `x;y;z` `teleport` parameter. None of the eleven devices in `spawns/Dion/CrumaTower.xml` carries one, so in Java the lookup throws and is logged, and nobody moves; the port warns the same way.
3. Compared and matching: the alarm's countdown, the passcode pages and memo moves; F175 (owner-only answers, the crushed recorder moving the quest at memo 3, the siren played by the device) stays fixed.

## 5. Den of Evil

Java `FrightenedRagnaOrc`, `RagnaOrcCommander`, `RagnaOrcHero`, `RagnaOrcSeer` vs `scripts/ai/areas/den_of_evil.rs`.

1. **M: one player could frighten only one orc at a time.** Java's `say`, `reward` and `despawn` timers are keyed by the orc (`say` and `despawn` with no player); the port's quest timers were keyed by player and name, so a second orc struck while the first still whimpered got no timer, and a second bribe lost its reward. **F** on the script timers, keyed as Java keys them. Test `two_frightened_orcs_whimper_each`.
2. **M: the whimper's period.** Java's repeating `say` timer draws its 3–7 s period once; the port drew a new delay at every line. **F**.
3. **M: the payout odds.** Java draws twice (`< 10` of 100 000 for ten million, else a fresh `< 1000` for a hundred thousand); the port used one draw for both. **F**.
4. **M: the adena landed in one heap on the orc.** `Npc.dropItem` scatters each stack within 70 and 20 up. **F** through `drop_item_from_npc`.
5. Compared and matching: the three leaders' escort groups and rolls; the bark ids.

## 6. Forge of the Gods

Java `ForgeOfTheGods`, `Rooney` vs `scripts/ai/areas/forge_of_the_gods.rs`.

1. **V: Rooney was never in the world.** No spawn list places him: Java's script constructor spawns him at one of 39 spots. The port had his quests (617, 901) but not the script, so neither quest could be started or handed in. **F** `forge_of_the_gods::spawn_rooney` at boot (`area::spawn_at_boot`) and `Rooney`: a player in sight while he idles gets "Welcome!", four minute-beats of grumbling follow, and on the fifth he moves to another spot and idles again. Test `rooney_is_placed_at_boot_and_moves_on`.
2. Compared and matching: the kill streak tiers and rolls of both floors, the 15 s refresh, the lavasaurus's 60 s `doDie` and its hate on the killer.

## 7. Forest of the Dead

Java `EilhalderVonHellmann` vs `game_loop/npc/area.rs`.

1. **V: Eilhalder walked by day.** Java spawns him only on a night transition with no instance held. The port spawned him whenever he was absent or dead at any transition, so a daytime boot put him in the forest at once, and a night kill brought him back at daybreak. **F**: daybreak only despawns. Test `eilhalder_comes_only_at_night`.

## 8. Pagan Temple

Java `PaganKeys`, `PaganTeleporters` vs `scripts/{pagan_keys,pagan_teleporters}.rs`.

1. **M: a key landed on the corpse's exact spot.** `npc.dropItem` scatters within 70. **F** through `drop_item_from_npc`.
2. Compared and matching: the three keys' 10 % and the auto-loot branch; the gatekeepers' marks, doors and 10 s closes; the mirrors' first-click teleports.

## 9. Garden of Genesis

Java `Apherus`, `ApherusLookout`, `Statues` vs `scripts/{apherus,statues}.rs`.

1. Compared and matching: the packages and the 7 % key; the gates' 40 % open and four guards; the invincibility break, the subordinates and their clean-up; the statues' keepers, the 15 min reuse and the Blessing of Garden caster. F218 (gates remembered open) stays fixed.

## 10. Guillotine Fortress

Java `GuillotineFortress`, `Spirit` vs `scripts/ai/areas/guillotine_fortress.rs`.

1. **M: the spirits lamented as far as any NPC talks.** `Spirit` says its lines with `broadcastSay(NPC_GENERAL, line, 1000)`; the port used the 1250 default. **F** (`npc_say_within`). Test `the_spirits_lament_within_a_thousand`.
2. Compared and matching: the Chaos Shield cast and break (F222 stays fixed), the Proof of Survival and Scaldisect.

## 11. Monster scripts

Java `FrozenLabyrinth`, `HotSprings`, `PlainsOfDion`, `LargeCocoon` vs their port files.

1. **M: the Delu called helpers from every instance, flat.** `forEachVisibleObjectInRange` is 3D and within the caller's instance, and skips a helper that is mid-swing (`isAttackingNow`); the port swept every NPC of the world by 2D distance and skipped any with a hate list. **F** through `QuestCtx::visible_npcs` (the region index) and the attack-end tick.
2. Compared and matching: the Frozen Labyrinth split on a physical skill; the four diseases and their level climb; the cocoons' fairies, the enraged set and the 10305 notification.

## Left

- **M** Apherus: Java sends any playable that enters the shut prison to town; the port's zone hook only hears players, so a summon walks in. The boss's own enter/exit is polled each second (port-time choice).
- **M** Eilhalder: Java's `isInCombat` is the attack-stance timer; the port reads a non-empty hate list.
- **M** Rooney: Java's teleport forgets everyone he had seen; the port forgets those outside the 3×3 regions of his new spot only (they are hundreds to thousands away, so only someone standing next to both spots notices).
- **M** BabyPets: the heal timer is keyed on the pet, not the owner (port-time choice, documented in the file); the logout cancel is the pet's despawn.
- **M** Cruma Tower teleport devices: no dist device has its `teleport` parameter, so the listener is never exercised either side.
- Backlog line "Not compared: the baby-pet and Sin Eater scripts; …" (round14-summons-pets §Left): the baby-pet half is compared here; the Sin Eater and `onTeleported` halves belong to batch 16, so the line was left for the main agent to trim.
