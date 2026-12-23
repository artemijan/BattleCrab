# Parity audit 9: HP, damage and the NPC side (core-model batch 3)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/model/actor/`. Port = `crates/gameserver/src`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise the reason it was left.

Port line numbers are from after this pass. Nothing in this pass was compiled or run; the main agent builds and tests after the merge.

Units: the 11 `actor/status/*` classes (AttackableStatus, CreatureStatus, DoorStatus, FolkStatus, NpcStatus, PetStatus, PlayableStatus, PlayerStatus, SiegeFlagStatus, StaticObjectStatus, SummonStatus); the rest of `Attackable` (hate list, over-hit, command-channel loot claim, champion, sweep/spoil state, returnHome); `Npc` (bypass/chat window, doDie with the MP reward, castle/hall lookup, say, spawn/decay); `Playable`. `Creature` and the stat finalizers were round 8 and are not redone here.

## 1. PlayerStatus

Java `status/PlayerStatus.java` `reduceHp` (lines 60-300) vs `combat/damage.rs` `player_receive_damage_ex` (1297) and its helpers.

1. **V: a summon's or pet's blow on a player went straight to HP.** Java soaks CP first for any `attacker.isPlayable()` (206), and the transfer-to-caster block does the same (184). The port asked `!is_npc_oid(attacker)`, and summons have NPC object ids, so their hits skipped CP (and the Shield of Faith caster's CP). **F** both now use `helpers::is_playable` (1357, 1244). Test `a_summons_blow_meets_cp_first`.
2. **V: the duel's "never lethal" cap ran before CP and only for the duel opponent.** Java caps at the HP cut, after CP and after the cheat-death listener (255-278): any blow that takes a duellist of a live duel to 0 — a player's, a summon's, a monster's, a fall — leaves 1 HP and calls `onPlayerDefeat`. The port compared the raw hit with HP before CP, so a blow CP would have soaked ended the duel, while a monster's lethal blow on a duellist really killed. The 1v1 also handed the win to the attacker and ended the duel inside the hit; Java sets the other duellist `WINNER` and the next per-second check ends it. **F** `duel::duel_lethal_guard(world, target, hp_damage)` (duel.rs 970) is called at the HP cut with what CP left; `on_player_defeat` (990) records the loser and, in a 1v1, the other side as winner; the condition tick reads `winner_team` for both duel kinds. The guard needs a live duel (countdown over: Java's `isInDuel` is set in `startDuel`). Tests `a_blow_cp_soaks_is_no_defeat`, `a_monsters_lethal_blow_is_a_duel_defeat`, `losing_blow_does_not_kill` and `a_summons_blow_cannot_kill_a_duel_opponent` (both updated: the duel now ends on the next check, and the summon test goes through the real damage path), `a_party_duel_fights_in_an_instance_and_returns_everyone` (call updated to the new signature).
3. **M: duel states were not consulted.** Java drops a player's hit on a duellist who is `DUELSTATE_DEAD` or `DUELSTATE_WINNER`, and a hit from a player outside the duel sets `DUELSTATE_INTERRUPTED` (110-127), which cancels a 1v1 at the next check (`Duel.java:929`). **F** `duel::player_hit_blocked` (duel.rs 223) folds DEAD (the `defeated` list), WINNER (`winner_team`, and a party surrender) and the interrupt (`Duel::interrupted`, read by the 1v1 tick). Tests `a_defeated_duellist_takes_no_more_player_damage`, `an_outside_hit_interrupts_the_duel`.
4. **V: every DoT tick printed "C1 has received S3 damage from C2".** Java sends the line only `if ((fullValue > 0) && !isDOT)` (220), and adds the damage pop-up parameter. **F** `player_receive_damage_ex` takes the hit's `DamageHit` (so `isDOT` and `directlyToHp` both reach it; drowning and falling pass `direct_to_hp`), gates the line and adds `SmParam::Popup` (1477). Test `a_dot_tick_sends_no_damage_line`.
5. **M: Transfer Pain took a share of a fall or a drowning tick.** Java's servitor transfer sits inside `attacker != null && attacker != player` (131); the port ran it for self-inflicted damage too. **F** (1379). Test `transfer_pain_moves_nothing_of_a_fall`.
6. **M: a player attacker was never told the servitor's share** (`YOU_HAVE_DEALT_S1_DAMAGE_TO_YOUR_TARGET_AND_S2_DAMAGE_TO_THE_SERVITOR`, 244, id 1130, checked against `SystemMessageId`). **F** sent beside the damage line; `transfer_damage_to_servitor` returns the share. Test `a_player_attacker_hears_the_servitors_share`.
7. **M, left:** on a duel defeat Java also sets the attacker's AI to ACTIVE with an ActionFailed, and `disableAllSkills` + stops the loser's regeneration (264-271). The defeat now ends the duel within a second and `restorePlayerConditions` refills everyone, so the window is one tick of the condition check; not ported.

## 2. SummonStatus, PetStatus, PlayableStatus

Java `status/SummonStatus.java`, `PetStatus.java`, `PlayableStatus.java` vs `combat/damage.rs` `npc_receive_damage` (564).

1. **M: a summon under a `TransferDamageToPlayer` buff kept all the damage.** `SummonStatus.reduceHp` sends the share to the caster when the caster is in the owner's party (split by the caster's party mates in range, as for a player) or, with no party, when the caster is the owner (the whole share). The effect already put `TransferDamageTo` on summons; nothing read it. **F** `transfer_damage_to_player` (1187) takes any victim, using the owner as the party anchor; `npc_receive_damage` applies it for summons ahead of the HP-block test, as Java does. Test `a_shielded_summon_sends_its_share_to_the_owner`.
2. **M: hitting a summon of a player outside your duel did not interrupt it** (`SummonStatus.java:28-31`). **F** through `duel::interrupt_on_npc_hit` (shared with §3.2).
3. **M: the owner never heard of hits on the pet.** `PetStatus.reduceHp` sends `YOUR_PET_RECEIVED_S2_DAMAGE_BY_C1` (id 1016) on every non-DoT blow, after the HP cut. **F** `pet_damage_notice` (962). Test `the_owner_hears_of_blows_on_the_pet_but_not_of_dot_ticks`. Java's first parameter is `addString(attacker.getName())`; the port sends the same name through the player/NPC name parameter the other damage lines use.
4. PlayableStatus has no logic of its own (constructors and the cast). Matching.

## 3. NpcStatus, FolkStatus, AttackableStatus

1. **V: town NPCs could be killed.** Every `Folk` subclass (Folk, Doorman, FortDoorman, KrateisCube/MatchManager, Merchant, Fisherman, FortLogistics, FortManager, PetManager, Teleporter, UCHelper, UCManager, VillageMaster, Warehouse) installs `FolkStatus`, whose `reduceHp` is empty, and none is an `Attackable`, so a hit adds no hate, makes no faction call and fires no `OnAttackableAttack`. With `AltAttackableNpcs = True` (the dist value) the port let a ctrl-attack take a gatekeeper's HP down to death. **F** `NpcTemplate::has_folk_status` (npc_data.rs 365; `UCTower` is a `Folk` that overrides `reduceCurrentHp` itself and is left out); `npc_receive_damage` treats such a hit as blocked and skips the hate, the faction call and the quest attack notice. Test `a_merchant_takes_no_damage_and_no_hate`.
2. **M: a duellist who hits an NPC did not interrupt the duel** (`NpcStatus.java:28-33`; only a player attacker counts). **F** `duel::interrupt_on_npc_hit` (duel.rs 249). Test `an_outside_hit_interrupts_the_duel`.
3. **M: over-hit was settled in the wrong place.** The damage handlers only arm the flag on an `Attackable` (`overhitEnabled(true)`); `AttackableStatus.reduceHp` then computes the excess from the value that reaches the status (after the damage-taken stats and the champion division) against the HP before the cut, and clears the flag whenever the mob survives — whoever's blow it was. The port computed the excess in the skill handler from the raw damage, armed it on any target, and left a stale record if a later blow that was not an over-hit skill failed to kill. **F** `record_overhit` (skills/effects/damage.rs 1093) only arms on an attackable NPC; `settle_overhit` (damage.rs 934) does the rest at the HP cut. Test `any_blow_that_leaves_the_mob_standing_disarms_it`; the existing over-hit kill tests pin the reward side.
4. SiegeFlagStatus (advanced HQ half damage, round 8 F16), DoorStatus and StaticObjectStatus (no logic beyond CreatureStatus) — matching.

## 4. CreatureStatus

Java `status/CreatureStatus.java` vs `combat/damage.rs` and `stats/regen.rs`.

Compared and matching: `reduceHp`'s gates (dead, HP-blocked unless DoT/consumption, the GM give-damage check), `stopEffectsOnDamage` and the stun/real-target breaks outside DoTs, the undying floor, `doDie` below 0.5; the regeneration amounts and the recoverable caps; the player regen packet. Left: the regen task's phase (Java starts it on the first loss, the port runs one global 3 s tick) — no observable difference beyond up to 3 s of first-tick offset. Not reached: the NPC `broadcastStatusUpdate` on MP-only regen (status-packet area).

## 5. Attackable

Java `Attackable.java` vs `combat/damage.rs`, `npc/ai/hate.rs`, `npc/ai/think.rs`, `npc/minions.rs`, `npc/bosses/raid_curse.rs`, `npc/mod.rs`.

1. **M: hate was fractional.** `addDamage(attacker, (int) value, skill)`: `(long) damage * 100 / (getLevel() + 7)`, integer division, then `hateValue *= HATE_ATTACK` on a long and `(int)` (719). A blow whose hate comes to 0 still adds 1 (`addDamageHate`'s two `aggro == 0` arms), and the damage tally sums `(int)` damage. The port used float maths throughout, so tiny hits added fractions of hate. **F** (damage.rs 705). Test `a_hits_hate_is_whole_numbers_and_never_zero`.
2. **M: a player's symbol totem drew the hate itself.** `addDamageHate` (762): an untargetable NPC summoned by a player hands damage and hate to the player. Totems cast as their own object, so mobs hated an object they could not target. **F** `hate::hate_holder` (hate.rs 155), used by the damage path, the attacked-without-damage wake and the minion assist. Test `a_players_totem_hands_its_hate_to_the_player`.
3. **V: a fake-dead player kept the mob's grudge.** `AggroInfo.checkHate` zeroes hate for `isAlikeDead()`; the port's `check_hate` looked only at real death. **F** (hate.rs 87). Test `feigning_death_stops_a_grudge_already_held`.
4. **M: `getHating` was not ported.** `thinkActive` weighs its most-hated pick with `getHating` (982), which strikes off a player who is hidden, invulnerable or spawn-protected, and any attacker no longer spawned or hidden, and stops the hate of an alike-dead one. The port read the raw hate. **F** `hate::get_hating` (hate.rs 112), used at think.rs 322. Test `an_invulnerable_target_is_struck_off_when_weighed`.
5. **M: only a player could earn the raid curse by attacking.** Java tests `attacker.getLevel() > getLevel() + 8` for any attacker (159) — a pet by its own level, a servitor or an NPC by its template's. **F** `raid_curse::should_curse` (64); the post-cast scan still admits players only, as Java's does. Test `an_over_levelled_non_player_attacker_is_cursed_too`.
6. **M: the Die packet's sweep flag followed the spoil mark, not the loot.** Java's `_isSweepable = isAttackable() && isSweepActive()`, i.e. spoil loot is actually waiting (`_sweepItems != null`). A spoiled mob that rolled nothing showed a sweepable corpse. **F** `npc_do_die` reads `sweep_items.is_some()` (npc/mod.rs 1178). Test `a_spoiled_corpse_is_marked_sweepable_in_its_die_packet` (updated, with the nothing-to-sweep case).
7. **J, kept:** `addDamageHate`'s trap clause tests the attacking *player's* trap, so in Java a player's own blows add no hate while their trap is triggered, and the trap's damage (its `asPlayer()` is null) does. The comment says "traps does not cause aggro"; the port does that.
8. **Left:** `ChampionEnable` is false on this dist, so the champion lottery's instance gate was not ported; the command-channel loot claim (`on_raid_attacked_loot_rights`) matches.

Compared and matching: the faction call and minion assist order around `addDamage` (round 7), `getMostHated` with the per-entry `checkHate` region test, the friendly-NPC hate filter, the spoil/sweep owner and old-corpse checks, `calculateRewards` (round 1), `getVitalityPoints`/`useVitalityRate` with the champion vitality setting, the corpse time and the spoiled/seeded extension.

## 6. Npc and Playable

Java `Npc.java`, `Playable.java`.

1. **M, left: `showChatWindow` sends ActionFailed for a non-talkable NPC and after the page.** The port's `Action` handler sends an ActionFailed at the end of every click, which covers the click path; the `Chat N` bypass and script-opened windows go without it. Adding it in `show_chat_window` would double it on the click path, so this waits for the `Action` tail to be reviewed with the client packets.
2. **J, kept:** `MpRewardTask` adds its per-tick MP `count - 1` times with an integer `DIFF`; the port gives all `count` ticks the float share, which is what the reward's configured total means.
3. **J, kept:** Blacksmith Pinter (30298) shows the academy page `30298-1.htm`, which the datapack does not have; the port serves the ordinary page.
4. **M, left:** `broadcastSay` with `NPC_GENERAL` uses a 1,250 radius; the port's say helpers take their radius from each caller, and moving them needs a per-caller review.

Compared and matching: `canInteract`, the PK deny windows, the auctioneer landing page and the script-owned id ranges, `doDie`'s decay timer and MP reward recipients, `Playable.doDie` (noblesse blessing, charm of luck, effects kept on death).

## Compared and found matching

CreatureStatus `reduceHp` gates and regeneration (§4); SiegeFlagStatus, DoorStatus, StaticObjectStatus, PlayableStatus (§2.4, §3.4); the mana shield and the cheat-death order in PlayerStatus; the offline-shop and Duelist Fury gates; the command-channel loot claim; the minion assist call count (two per hit); the reward side of `Attackable` (round 1); `Npc.canInteract`, the PK deny windows, the decay timer; `Playable.doDie`.

## Not reached

`Npc.getCastle`/`getClanHall` lookups and their range rules; `Attackable.returnHome` (only reached through round 8's attack-timeout teleport); `Playable.checkIfPvP` and the rest of `Playable` past `doDie`; `Npc.sendInfo`/`NpcInfo` details (info-packet area); the olympiad branch of `PlayerStatus.reduceHp` (pending revive at 0 HP); the NPC MP-only regen StatusUpdate; party-duel `isDuelistInPvp`/zone checks (Java runs them for a 1v1 only, and the port's 1v1 checks separation and the interrupt but not the zone list or `isDuelistInPvp`).
