# Parity audit 5: boss scripts (A)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `dist/game/data/scripts/ai/bosses/` (and the instance scripts for Zaken, Frintezza and Baylor). Port = `crates/gameserver/src`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug.
Outcome: **F** = fixed in this pass (with a test); otherwise the reason it was left.

Line numbers on the port side are from before this pass.

## 0. Shared: `GrandBossManager`

1. **V: a live grand boss is never stored.** Java `GrandBossManager` runs `storeMe` every 5 min and at shutdown, writing each live boss's location, heading, HP and MP. The port never updates `loc_*`/`current_hp` while a boss lives (`grand_boss.rs`), so a restart puts a hurt boss back at full health where it last respawned. **F** `grand_boss::store_all` (5 min `GrandBossStore` beat armed at boot, and `shutdown_flush`).
2. **V: per-script spawn points ignored.** Java's unlock timers spawn at script points (Queen Ant `QUEEN_NEST`, Core `CORE_DEFAULT_SPAWN`, Orfen a rolled roaming point, Antharas `ANTHARAS_IDLE_LOCATION`, Valakas hidden at `LOC_VALAKAS_HIDE`); the port spawned every boss at its stored row. **F** `grand_boss::script_spawn_point`.
3. **M: the respawn spread was drawn in whole hours** (`grand_boss.rs:155-158`); Java draws `getRandom(-range, range)` in milliseconds. **F** (round 6) `RespawnWindow::delay_millis`, used by every grand boss and by Ramona; the timer is scheduled with `ms_to_ticks`. Test `the_respawn_spread_is_drawn_in_milliseconds`.

## 1. Antharas

Java `ai/bosses/Antharas/Antharas.java` vs `game_loop/npc/bosses/antharas.rs`, `scripts/ai/bosses/antharas_heart.rs`.

1. **V: html events.** The dist pages send `ENTER` / `EXIT`; the port matched `enter` / `teleportOut` (`antharas_heart.rs:50-58`), so the buttons did nothing. **F**
2. **V: restart while WAITING or IN_FIGHT re-arms nothing.** Java's constructor restarts `SPAWN_ANTHARAS` (WAITING) or `CHECK_ATTACK` + `SPAWN_MINION` (IN_FIGHT) and spawns at the idle point for every state but IN_FIGHT. **F** `antharas::on_spawned_from_record`.
3. **V: the idle reset (`CHECK_ATTACK`, 15 min) left the fight state.** Java `resetFightState` zeroes the minion count, multiplier and top-three threat, and cancels `SPAWN_MINION`; the port kept `AntharasMinions` and `BossThreat` and the wave beat kept spawning (`antharas.rs:745-768`, `handle_wave:114`). It also moved him with a silent `set_position`. **F** removes both components, `relocate_npc` to the idle point, and the wave beat stops on a dead boss or a missing state.
4. **V: the minion multiplier started at 1.** Java starts at 0, so the first two waves are one pair each (`antharas.rs:73-80`). **F**
5. **M: Behemoth kills did not free a slot.** Java `onKill(BEHEMOTH)` by a killer in the nest does `_minionCount--`. **F** `antharas::on_behemoth_killed`.
6. **V: `START_MOVE` teleported him silently to the end point** (`antharas.rs:285`); Java walks (`MOVE_TO`). **F** `ai::move_npc_to`.
7. **V: hero greeting missing.** Java (`AntharasRecognizeHero`) shows NpcString 1000520 with the first hero within 4000, position 2, 4000 ms, to the nest. **F** (new config key, default true as in the ini).
8. **V: death camera on object 0** (`antharas.rs:883`). **F** the camera is on Antharas.
9. **V: no earthquake on respawn.** Java `CLEAR_STATUS` sends `Earthquake(185708,114298,-8221,20,10)` to every online player. **F**
10. **V: skill hits weighted as melee.** `damage.rs:784` passed `is_melee = true` for every hit; Java's ×1000 is only for `skill == null`. **F** passes `!hit.skill` (also for Baium).
11. **M: breath 4110 cast at level 1;** Java uses level 2. **F** (round 6) `Choice::level`, the breath goes out at level 2 (`the_breath_attack_is_cast_at_level_two`).
12. **V: sandstorm / fear phase and the bombers are missing.** **F** (round 6) a finished Terror (4108/5092) arms `TID_USED_FEAR` (7 s): he drops his AI (`CoreAiDisabled`) and walks to (177648,114816,-7735); `TID_FEAR_MOVE_TIMEOVER` re-issues the walk three times 5 s apart, then puts him there; on arrival he takes his AI back and each of the 18 `antaras_clear_npc_*` points sends six Dragon Bombers (29070, 50-100 off the point, 15 s to live) at its template's `suicide<n>_x/y`; `TID_FEAR_COOLTIME` (5 min) allows the next; the idle reset drops it all. Bombers cast 5042 and die on arriving, on a player entering aggro range, or on a blow from within 230 (`antharas::Sandstorm`, hooks in `scripts/ai/bosses/antharas_heart.rs`). Java spawns each invisible point NPC only to read its template and delete it; the port reads the template and places none.
13. **M: `manageSkills` is not re-run after a spell or on `CHECK_ATTACK`;** **M** core AI not disabled during the cinematic; **M** per-minute `getRandom(10)` hate decay; **M** threat-slot tie-break; **M** `SET_REGEN` armed from `onSpawn` always; **M** entry distance 3D 1000 of the Heart vs 2D of the leader; **M** respawn rolled in whole hours; **M** wave adds placed without the random offset. **F** (round 6): `onSpellFinished` arms `MANAGE_SKILL` (1 s) and `CHECK_ATTACK` decays every slot above 10 by `getRandom(10)` then runs `manageSkills`, which now returns while casting, AI-disabled or out of combat; `SPAWN_ANTHARAS` disables his AI until `START_MOVE`; the top slot is read Antharas's way (the secondary wins a tie with the primary, the tertiary must beat the pick); `SET_REGEN` is armed from every spawn and stops only on his death (Java cancels it on the idle reset and never re-arms it until a restart, a plain bug, not copied); the Heart gathers members within 3D 1000 of itself. Wave adds: not a gap, Java's `addSpawn(id, npc, true)` is the summon-spawn overload, which adds no offset (the port now also uses his heading, as Java does). Left: the respawn in whole hours, which is the shared `grand_boss` respawn roll for every boss, not this script's.

## 2. Baium

Java `ai/bosses/Baium/Baium.java` vs `game_loop/npc/bosses/baium.rs`, `scripts/ai/bosses/baium.rs`.

1. **V: html events** `ENTER` / `WAKE_UP` / `EXIT` vs the port's `enter` / `wakeUp` / `teleportOut` (`scripts/ai/bosses/baium.rs:50-71`). **F**
2. **V: no speech at `PLAYER_KILL`.** Java says NpcString 22937 with the waker's name and, with `BaiumRecognizeHero`, shows 1000521 naming the first hero in zone 70051. **F**
3. **V: skill hits weighted as melee** (`damage.rs:769-779`). **F** (see Antharas 10).
4. **M:** `PLAYER_PORT`/`PLAYER_KILL` fallback to another player within 16000; `SPAWN_ARCHANGEL` attacks a dead waker with no status check. **F** (round 6) a waker beyond 16000 is replaced at `PLAYER_PORT` by a living player within 2000 of Baium in the lair (who is then struck at `PLAYER_KILL`; a waker still beyond 16000 is not); `SPAWN_ARCHANGEL` runs only IN_FIGHT, and with the waker dead Baium engages a living lair player instead. The port takes the nearest such player where Java takes the first its scan yields.
5. **V: `onCreatureSee` threat (clerics get slots) missing; `onSpellFinished` re-run of `manageSkills` after 1 s and the snap back to (116033,17447,10107) outside zone 70051 missing; archangel skills 4132 (10 %) and 4133 (5 %, below 50 %) missing.** **F** (round 6) `baium::on_creature_see` (10000 + jitter, floor aggro 1000, clerics 2000/3000/6000/10000 by Baium's health), `baium::on_spell_finished` (`BaiumManageSkills` in 1 s, relocation when outside the zone), `baium::on_archangel_attacked` (spear at the most-hated within 1000 in the zone, else the attacker; self-heal below half). Java seats every creature it sees, his own archangels included, which then hold slots `manageSkills` cannot cast at; the port seats only players and summons (a plain bug, not copied).
6. **M:** `manageSkills` gates (`coreAIDisabled`, `!inCombat`); archangel hits do not count as activity; archangel targeting; archangels despawn 5 s after the kill vs `CLEAR_ZONE`; respawn in whole hours. **F** (round 6) `manage_and_cast` returns while casting, AI-disabled (the awakening now sets `CoreAiDisabled` until `SPAWN_ARCHANGEL`) or out of combat; a blow on an archangel resets Baium's inactivity clock; `SELECT_TARGET` keeps the most-hated while it is a living player in the zone, else takes the nearest within 1000, wiping the old hate on a switch, and regroups on Baium with nobody; after the kill the beat stops and the archangels stay until `CLEAR_ZONE`. Java's no-target branch has an archangel within 40 of Baium attack Baium (flagged `?` in the script), a plain bug, not copied. Left: the respawn in whole hours (shared `grand_boss` roll, see Antharas 13).
7. **J:** a kill outside the zone and a WAITING restore without the stone; the port spawns the stone (the fix). Left as is.

## 3. Core

Java `ai/bosses/Core/Core.java` vs `game_loop/npc/bosses/core_boss.rs`.

1. **V: only 3 of the 19 minions spawned.** Java places 10 Death Knights (29007), 5 Doom Wraiths (29008) and 4 Susceptors (29011) at fixed points. **F**
2. **M: a minion killed while Core lives came back at its spawn point;** Java respawns it after 60 s where it fell. **F**
3. **V: no exit cubes.** Java spawns two Teleportation Cubics (899099) for 15 min at (16502,110165,-6394) and (18948,110166,-6397). **F** (`scripts/ai/bosses/core_cube.rs` serves `899099.html`).
4. **J: the cube page's buttons have no handler in Java.** **F** the two buttons go to (17719,115590,-6584) and (17253,114232,-3440), what the page offers.
5. **M: the death lines lacked the third, empty NpcString 18568.** **F**
6. **M: minions were not raid minions** (`setIsRaidMinion`). **F**
7. **M: Core came back at its stored row, not `CORE_DEFAULT_SPAWN`.** **F** (shared item 2).

## 4. Orfen

Java `ai/bosses/Orfen/Orfen.java` vs `game_loop/npc/bosses/orfen.rs`.

1. **V: no guards.** Orfen's template has no `Privates`, so `spawn_minions` placed nothing; Java spawns four Raikel Leos (29016) at ±100, raid minions. A guard killed while she lives comes back after 360 s where it fell; the rest despawn 20 s after her death. **F**
2. **V: no `check_orfen_pos` (10 s).** Java: teleported and above 95 % HP, or out of zone 12013 and not teleported → a random roaming point 1-3 and `teleported = false`; teleported and out of the zone → the nest. **F** `orfen::handle_check`.
3. **M: no `check_minion_loc` (10 s).** A guard more than 3000 away is put back beside her and her aggro is cleared. **F** (same beat).
4. **V: the half-HP retreat was a silent `set_position`** and did not change her spawn point. Java `setSpawnPoint(0)` clears aggro, makes the nest her spawn and teleports. **F**
5. **V: the respawn point.** Java rolls `getRandom(10)`: < 4 → (55024,17368,-5412), < 7 → (53504,21248,-5486), else (53248,24576,-5262). **F**
6. **M: the drag said nothing and ignored summons.** Java says one of NpcStrings 1000028-1000030 with the attacker's name, and its `attacker` is the acting player, so a summon's hit drags its owner. **F**
7. **M: no `onSkillSee`.** A skill with a positive effect point seen within 1000, one time in five: one of 1000028-1000031, the caster is pulled in and paralysed. **F** (`scripts/ai/bosses/orfen.rs`).
8. **J: Riba Iren `onAttack` casts 4516 on the attacker** (a heal on the player). **F** the heal goes to Orfen (as the port already did), and now skips while Riba Iren is casting, as Java does.

## 5. Queen Ant

Java `ai/bosses/QueenAnt/QueenAnt.java` vs `game_loop/npc/bosses/queen_ant.rs`.

1. **V: the larva was undying and paralysed.** Salvation sets `setImmobilized(true)` and `setUndying(false)`. **F**
2. **V: the nest was not cleared on spawn.** Java sends everyone in zone 12012 to (-19480,187344,-5600) (33 %), else evenly to (-17928,180912,-5520) or (-23808,182368,-5600). **F**
3. **M: no `action` beat.** Every 10 s, one time in three, social 3 or 4. **F**
4. **M: a boot restore outside zone 12012 should go to the nest.** **F** (shared item 2).
5. **V: nurses and royal guards came back on the 300 s raid default.** Java's `onKill` gives nurses 10 s and royal guards 280-319 s. **F**
6. **M: the raid curse on aggro range is not checked.** **F** (round 6) `queen_ant::on_aggro_range_enter`, from the AI's aggro-range notice: Queen, larva, nurses, guards and royal guards curse a player more than 8 levels above them one time in four (4215 for a mage, else 4515, cast 300 ms) unless he already wears it, and put him on their hate list at 0. Java's summon branch has no caller here (no summon aggro-range event). Tests `an_overlevelled_player_entering_her_range_is_cursed`, `an_overlevelled_mage_entering_her_range_is_silenced`.

## 6. Valakas

Java `ai/bosses/Valakas/Valakas.java` vs `game_loop/npc/bosses/valakas.rs`, `scripts/ai/others/valakas_teleporters.rs`.

1. **V: the gatekeepers opened doors 24210004-6;** Valakas's are 25140004-6 (Java `ValakasTeleporters`, `DoorData.xml`). **F**
2. **V: restart while WAITING or FIGHTING re-arms nothing.** **F** `valakas::on_spawned_from_record`.
3. **V: not invulnerable while dormant, waiting or in the intro.** Java hides him at (220963,-104895,-1620), invulnerable, until spawn step 10. **F** (and the move into the lair is a real teleport now).
4. **V: cinematic delays truncated to whole seconds** (`valakas.rs:410`, `:552`). **F** `ms_to_ticks`.
5. **V: hero greeting missing** (`ValakasRecognizeHero`). Java builds the line as a plain string; the port sends the matching NpcString 1000520. **F**
6. **M:** the idle reset moved him silently. **F** `relocate_npc`.
7. **M:** round 6:
   - snap back to `LOC_VALAKAS_LAIR` after a cast that ends outside zone 13010: **F** `valakas::on_spell_finished`, called from the cast's finish (test `a_cast_off_the_lair_floor_snaps_him_back`);
   - `oustAllPlayers` sends to town, not to the cube exit (the 15-minute clear and the idle reset): **F** (test `remove_players_ousts_lingering_players_through_the_loop`, updated);
   - a summon's hit skipped the attack rules: **F** the owner is judged (test `a_summons_hit_from_outside_kills_its_owner`);
   - HP percent truncated to a whole number: **F** (test `valakas_reads_his_health_in_whole_percents`);
   - the recovery is cast (`doCast`), only when the level he wears differs: **F** (test `valakas_casts_his_recovery_when_its_level_changes`);
   - skill range 3D with collision radii: **F**, no own test (the test NPCs have no collision radius, so 2D and 3D agree on a flat floor; the existing cast tests still cover the in-range path);
   - roaming only where `canMoveToTarget` allows: **F**, no test (tests run without geodata, so the check always passes);
   - respawn in whole hours: **F** by shared item 3;
   - target choice (Java: any visible living playable, summons included, kept while in his surrounding region; port: living players in the lair zone): still left (round 6 ran out).
8. **J:** the recovery level oscillation (the port already fixes it); the entry counter never resets (copied, as the plan records).

## 7. Sailren

Java `ai/bosses/Sailren/Sailren.java` vs `game_loop/npc/bosses/sailren.rs`, `scripts/ai/bosses/sailren_altar.rs`.

1. **V: html events** `ENTER` / `EXIT`. **F**
2. **V: the cube's first talk teleported at once;** Java shows `32107.htm`. **F**
3. **V: no fight status:** a second party could enter during a fight. **F** `SailrenFight` (refusal order 01 → 04 → 05 → 03 → 02, as Java).
4. **V: no one-hour lock after the kill** (`SailrenRespawn` global, `32109-04`). **F**
5. **V: no `TIME_OUT` (3 200 000 ms) and no `CHECK_ATTACK` (120 s, idle 600 000 ms).** **F**
6. **V: no clean-up after the kill:** the cube lives 300 s, then `TIME_OUT` clears the zone. **F**
7. **V: the intro cinematic (movie NPC 32110, skill 5090, cameras) is missing.** **F** (round 6) `sailren::intro_shot` and the `ANIMATION` / `CAMERA_n` timers: the pivot 30 above Sailren for 26 s, casting 5090 every 2 s, the opening shot and six more at Java's delays, all to Sailren's zone. Test `sailren_enters_with_his_cinematic`.
8. **M:** gathering is 3D 1000 of the statue; the exit town is hard-coded; any `.html` is served. **F** (round 6) members within 3D 1000 of the statue go in; the cube's exit is `teleport_to_town`; only the four pages Java serves are. Tests `the_statue_gathers_who_stands_near_it`, `the_cube_sends_survivors_to_the_nearest_town`, `the_statue_serves_only_its_own_pages`.
9. **J:** a kill outside the zone is ignored. Left as is.

## 8. Frintezza (Last Imperial Tomb)

Java `instances/LastImperialTomb/LastImperialTomb.java` vs `scripts/ai/bosses/frintezza/last_imperial_tomb.rs`, `game_loop/npc/bosses/frintezza.rs`.

1. **V: `KILL_NPCS` lacked 18332 (Hall Keeper Patrol),** so the first room never cleared. **F**
2. **V: entry skipped the template's conditions** (party/CC, leader, item 8073, 21-35 members, level 80, re-entry, max worlds). **F** entry goes through `enter_instance`.
3. **V: the guide (32011) and the cube (29061) acted on first talk;** Java shows their pages. **F**
4. **V: `onEnter` did not take the 8556 dewdrops; a re-entry after status 3 did not go to (-87773,-151624,-9168).** **F**
5. **V: the Hall Alarm (18328) was not immobile/AI-less; the dummies 29052/29053 were not invulnerable.** **F**
6. **V: the dewdrop (2276) went through `on_attack`, which never fires for a skill on a portrait;** Java uses `onSkillSee`. **F**
7. **V:** round 6, all **F**:
   - Scarlet casts 5004 (and runs) at `INTRO_20` (test `scarlet_wakes_casting_her_intro_skill`);
   - the first morph is a real cast of 5017 with a song (test `scarlet_morphs_at_eighty_then_twenty_percent_into_its_final_form`);
   - the second morph runs Java's steps: freeze party, demons and Scarlet, cancel the song and re-arm its 90 s timer, then `SCARLET_SECOND_MORPH_CAMERA_1`..`_9` (gesture, prelude, turn, the first form's death by her own hand, the final form where she fell, social 2, hand-back and song) (same test, and `the_second_morph_restarts_the_song_clock`);
   - Scarlet's second death kills the portraits and demons and calls `finishInstance` (test `killing_the_final_form_runs_the_finish_cinematic`);
   - Scarlet's AI: a 500 ms `getSkillAI` that keeps skill and target (re-picks one time in three or when the target dies), casts when in the skill's cast range (3D + collision) and lets the target go, else follows; a 5 s retarget; a new beat after every cast (`onSpellFinished`). Java's `getRandomTarget` means to skip players more than 100 above or below her but writes it with `&&`, so it never holds; the port applies the intent (J). Test `scarlet_keeps_her_target_and_follows_it_into_range`.
8. **M:** round 6:
   - weapons 8204 (right, first form) / 7903 (left, final form): **F** (in the morph test);
   - the finish cinematic runs Java's `FINISH_CAMERA_1`..`_5`, Frintezza dies by the finisher's hand rather than vanishing: **F** (test `killing_the_final_form_runs_the_finish_cinematic`);
   - intro camera values `INTRO_2`, `INTRO_5`, `INTRO_15`: **F** (test `the_intro_plays_its_full_camera_choreography_off_the_dummies`, updated);
   - NpcStrings 1000526 (prelude) and 1000522-1000527 (songs, `SKILL_MSG` order) instead of text; the 5007 animation uses the song's own hit time: **F** (test `the_second_morph_restarts_the_song_clock`);
   - both morphs on one blow: **F** (test `one_heavy_blow_arms_both_morphs`);
   - room aggro (`attackPlayer`: a random living visible member, 500 hate, run; no one: walk to the room centre): **F** (test `a_spawned_room_immediately_aggros_the_intruder`, updated);
   - song debuff roll: still left. Java calls `doCast` per player, but an NPC casts one skill at a time, so only the first player's cast goes through; copying that needs a cast queue the port does not have, and the port already does what Java means (everyone);
   - demon cap: Java's `>` lets a 25th demon in; the port keeps 24, the cap Java means (J).
9. **J:** suicide soldier 18333 NPE in Java. Left.

## 9. Zaken (Cavern of the Pirate Captain)

Java `instances/CavernOfThePirateCaptain/CavernOfThePirateCaptain.java` vs `scripts/ai/bosses/zaken/cavern_of_the_pirate_captain.rs`.

No new finding. The port's `call` (`:89-93`) also checks that the player is still in the instance before the crew attacks; no effect in play. Left.

## 10. Baylor (Baylor Warzone)

Java `instances/BaylorWarzone/BaylorWarzone.java` vs `scripts/ai/bosses/baylor/baylor_warzone.rs`.

1. **M, unconfirmed: the third eye may be deleted before shot 19.** `on_spell_finished` (`:269`) deletes every eye. Whether that drops camera shot 19 (`:240`) depends on whether the 5401 cast time is scaled by attack speed. **F** (round 6): confirmed, shot 19 was lost. Eye 3 now stays while `START_SCENE_19` is pending and goes after the last shot. Java's own `NPC_DESPAWN` in `START_SCENE_15` would delete it before shots 18 and 19 (J); the port keeps the shots. Test `both_baylors_come_and_fall` (now expects all shots, the last at 700).
2. **M: `START_SCENE_12` does not turn off the Baylors' random animation** (`:95-96`). **F** (round 6) (in `both_baylors_come_and_fall`).
3. **M: the script's own party checks before the template's:** "Player <name> must come closer." (1000, 3D) to the leader, and `C1_MAY_NOT_RE_ENTER_YET` to the other members (`:139-161`). The port relies on the template conditions, which send other messages. **F** (round 6) `party_ready`. Test `the_portal_checks_the_party_itself_first`.
4. **M: `START_SCENE_14` without eye 29109 skips the guards' salute** (`:110-112`); Java salutes and skips only the camera. **F** (round 6). Test `the_guards_salute_without_the_third_eye`.

## 11. Beleth (leftovers)

Java `ai/bosses/Beleth/Beleth.java` vs `scripts/ai/bosses/beleth.rs`. Items already in the plan (statuses, F-numbers) are left out.

1. **M: the closing scene's camera (29122) was spawned with the centre's heading 49152** (`:398`); Java uses `new Location(16323, 213170, -9357)`, heading 0. **F** (no test: the heading only changes how the client frames the shot).
2. **M: reach measured in 3D.** Java measures 890 (fireball reach), 500 and 900 (`onAttack`) in 2D; the port used `within_3d` (`:546`, `:744`, `:750`). **F**
3. **M: the chase is timed with the template run speed,** not the live speed (`:552-553`). **F** (round 6) the live `Speeds::move_speed()`. Test `beleth_times_his_chase_with_his_live_speed`.

## Compared and found matching

- Zaken: NPC ids, templates 133/135, all 36 candles and 15 rooms, `getRoomByCandle`, the room roll, timers 500/3000/3000/5000 ms, NpcStrings 1800866, 1800867, 1911119, the crew counts, the spawn spread, the Vorpal table, the reward range, `finishInstance`.
- Baylor: NPC ids, skills 5401/5402, the battle port and doors 24220008-24220019, all 19 camera shots and delays, `BS06_A`, the guard groups, scenes 12-13, the gestures, `onSpellFinished`, `onCreatureSee`, the entry messages, the death handling.
- Beleth: NPC, door, zone, item and skill ids; every camera shot and delay; all spawn points; the likeness ring and the 32-strong wave; the 900 000 ms call-off; the ring heir; `onSkillSee`, `onAggroRangeEnter`, `onAttack`, `onSpawn`; the coffin pages; the Wormhole pages, party checks and destination; the config values.
- Antharas: the camera chain and its delays, the wave ladder, the entry ladder and its pages, the regen bands, the 15-minute reset timing.
- Baium: the six-beat cinematic, the threat ladder, the skill pools, the strider debuff, the entry flow.
- Core, Orfen, Queen Ant: NpcStrings, skills, the nurse rotation and the leashes not listed above.
- Valakas: the cinematic tables, the attack verdicts, the skill pools, the entry flow, the 15 exit cubes.
- Sailren: the wave order and the Gazkh check.

## Not reached

- Every item above marked "Not reached in this batch": the large V items (Antharas sandstorm and bombers, Baium's creature-see and archangel skills, the Sailren intro, the remaining Frintezza/Scarlet sequence) and the M items around them.
- All grand bosses: the respawn spread is drawn in whole hours (`grand_boss.rs:155-158`); Java draws it in milliseconds. **F** (round 6), section 0 item 3.
- Round 6 left: Valakas's target choice (section 6 item 7) and the Frintezza song debuff roll (section 8 item 8).
