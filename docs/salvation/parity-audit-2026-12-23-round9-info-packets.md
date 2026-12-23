# Parity audit 9: info and status packets

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`. Port = `crates/gameserver/src`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Port line numbers are those before the fixes (2434942bc). Nothing in this round was compiled or run by the auditing agent; the tests listed are new or adjusted and run with the next build.

Units (network batch 2 of `coverage/core-network.md`): `UserInfo`, `CharInfo`, `NpcInfo`, `SummonInfo`, `AbstractMaskPacket`, `StatusUpdate`, `EtcStatusUpdate`, `AbnormalStatusUpdate`, `ExAbnormalStatusUpdateFromTarget`, `ExUserInfoAbnormalVisualEffect`, `ExUserInfoCubic`, `ExUserInfoInvenWeight`, `ExUserInfoEquipSlot`, `ExVitalityPointInfo`, `ExVitalityEffectInfo`, `ExAdenaInvenCount`, `ExRegenMax`, `RelationChanged`, `StaticObjectInfo`, `DoorStatusUpdate`, `ExChangeNpcState`, `ExPetInfo`, `PartySpelled`, `ShortBuffStatusUpdate`, `NpcInfoAbnormalVisualEffect`, `ServerObjectInfo`, `FakePlayerInfo`, `ExSetCompassZoneCode`, `enums/UserInfoType`, `enums/NpcInfoType`, `enums/StatusUpdateType`. `ExBrPremiumState` sits in batch 13 and was not covered.

## UserInfo

1. **M: a hidden GM's title.** Java `UserInfo.java:92-94` replaces the title with `"[Invisible]"` when `isGM() && isInvisible()`; port `network/user_info.rs:301` always wrote `p.title`. **F** `PlayerView.invisible` (from `AdminFlags.hidden`), the title and its block size follow it. Test `admin_tests/guard.rs` `a_hidden_gms_own_user_info_titles_them_invisible`.
2. **M: the CLAN block read the visible (appearance) pledge.** Java `UserInfo.java:304-310` writes the raw `getClanId`/`getClanCrestId`/`getAllyId`/`getAllyCrestId`, so a cursed-weapon wielder or a Ceremony of Chaos fighter still sees their own pledge in their UI; port `user_info.rs:303-309` used `visible_*` (blanked). **F** raw fields; `getAllyCrestId` is 0 without an alliance as in Java.
3. **M: the large crest ignored castle/hall ownership.** Java `Player.getClanCrestLargeId` is 0 unless the clan owns a castle or a clan hall; port wrote the mirrored crest unconditionally (`user_info.rs:304`, `player_info.rs` `char_info_state`). **F** `player_info::clan_crest_large_id(world, clan_id)`, filled into `PlayerView.clan_crest_large_id` by `of_world` and by the enter-world burst (`client/lobby.rs`), and used by `CharInfo` and `SummonInfo`. Test `crafting_tests.rs` `user_info_carries_the_crest_raid_points_and_cursed_stage` (adjusted: the crest shows once the clan owns a castle).
4. **M: MOVEMENTS never wrote 2.** Java `insideZone(WATER) ? 1 : isFlyingMounted() ? 2 : 0`, `isFlyingMounted` = a flying transform; port `user_info.rs:353` wrote only the water bit although `Player.transform_flying` exists. **F** shared `user_info::movement_kind`, used by `UserInfo` and `CharInfo`.
5. **M: the exp bar fraction in double precision.** Java computes it in `float` and widens (`UserInfo.java` `(float)(exp - base) / (next - base)`); port `Player::exp_percent` divided in `f64`. **F** float division.
6. **Left (no effect): every block is always sent.** Java sends only the requested `UserInfoType` components on partial updates; the port always sends the full mask. A superset carries the same values.

## CharInfo

1. **M: the invisible byte and the GM see-invisible variant.** Java `CharInfo.java:183,192,244-252`: `isInvisible()` byte, and for `gmSeeInvis` the title `"Invisible"` plus STEALTH appended to the abnormal list; port `char_info.rs:228` wrote 0 and had no variant (hidden players were suppressed wholesale). **F** `CharInfoState.invisible` / `gm_see_invis`; `visibility::char_info_sight` is Java's `Player.isVisibleFor` (`!isInvisible() || viewer.isGM()` or the same party) and picks the variant (`isInvisible() && viewer.isGM()`, `Player.sendInfo`); used by `send_char_info_with`, `player_info::broadcast_char_info_now` and `set_invisible`. The latter now sends `DeleteObject` only to those who can no longer see (`WorldObject.setInvisible`) and redraws the rest. Test `admin_tests/guard.rs` `a_hidden_gm_reaches_gms_with_the_invisible_variant_and_the_party_plainly`.
2. **V: a non-visual transform replaced the model.** Java `Creature.getTransformationDisplayId` returns 0 when `!_transform.isVisual()` (`is_visual="0"`, transforms 312–318); port `transform_data.rs` had no flag and `admin/transforms.rs:196` stored the display id regardless. **F** `Transform.visual` parsed, display id 0 when not visual. Test `transform_data.rs` `is_visual_defaults_on_and_reads_zero_as_off`.
3. **M: the water/fly byte.** Same as UserInfo 4. **F**.
4. **M: the large crest.** Same as UserInfo 3 (CharInfo additionally blanks it while the pledge is hidden, as Java's `getVisibleClanLargeCrestId` does). **F**.
5. **M: the knownlist path built CharInfo from the store-only view.** `visibility::char_info_bytes` used `PlayerView::of`, so the water byte was always 0 there. **F** `of_world`.
6. **M: broadcast delay.** Java schedules `_broadcastCharInfoTask` at 100 ms; port 50 ms (`player_info.rs` `broadcast_user_info`). **F** 100 ms; both round to one tick.
7. **J (kept): the reputation and large crest under a disguise.** Java blanks the clan reputation in CoC (`visible_name`) and the large crest under a cursed weapon through the appearance getters; the port keeps both.
8. **Left (M): `RelationCache`.** Java's broadcast sends `RelationChanged` only when the cached relation changed; the port's coalesced broadcast does not send one at all (the knownlist path and the pvp/siege paths do). No visible difference found.

## ExUserInfoAbnormalVisualEffect

1. **M: transform id.** Java `ExUserInfoAbnormalVisualEffect.java:25` writes `getTransformationId()`; port callers (`admin/flags.rs:53,394`, `admin/transforms.rs:448`, `skills/abnormal.rs:165`, `effects/continuous.rs:816`) passed the display id. **F** `Player.transform_id`.
2. **J (kept): STEALTH written once.** Java appends STEALTH even if the set already holds it; the port does not duplicate it.

## StatusUpdate

1. **V: heals drew no floating number and the caster was never sent.** Java `StatusUpdate.addUpdate` sets `_isVisible` for a playable's `CUR_HP`/`CUR_MP`/`CUR_CP`, and `addCaster` writes the caster only then; port `status.rs:31` always wrote caster 0 and visible 0. **F** `status_update(object_id, playable, caster, updates)`; all 26 call sites pass `playable` (`helpers::is_playable` where the object may be an NPC or a summon); the heal paths (`skills/instant.rs` `notify_heal`, `hp_cp_heal` through `broadcast_hp_bar`) pass the healer. Test `status.rs` `status_update_marks_a_playables_vitals_visible_with_the_caster`.

## EtcStatusUpdate

1. **V: the danger-area icon never lit.** Java `EffectZone.onEnter/onExit` set `ZoneId.DANGER_AREA` (unless `showDangerIcon="false"`) and resend `EtcStatusUpdate`, whose mask bit 0x02 draws the icon; port `helpers/send.rs:142` never set the bit and `EffectZoneParams` had no `showDangerIcon`. **F** `EffectZoneParams.show_danger_icon`, `ZoneFlags.danger_area`, `zones::update_danger_and_compass` resends on a flip. Tests `effect_zone_tests.rs` `an_effect_zone_lights_the_danger_icon_and_the_altered_compass`, `an_effect_zone_without_the_danger_icon_sends_no_etc_status`.

## ExSetCompassZoneCode

1. **V: only PEACE and GENERAL.** Java `Player.revalidateZone` picks ALTERED (0x08, an effect zone), SIEGEWARZONE2 (0x0B, an active siege zone), PVPZONE (0x0E), PEACEZONE, NOPVPZONE, else GENERAL; port `zones.rs:62` only peace/general. **F** the full order, computed after the siege state refresh. NOPVPZONE has no zone on this datapack. Java's `updatePvPStatus` on leaving a siege for GENERAL is the flag `refresh_siege_zone_flag` already starts. Tests as EtcStatusUpdate.

## AbnormalStatusUpdate

1. **M: time as a plain short.** Java `writeOptionalInt(time)` (`AbnormalStatusUpdate.java`); port `enter_world.rs:621` `write_i16`, so a buff over 32,767 s wrapped. **F** the row writer shared with `PartySpelled`/`ExOlympiadSpelledInfo` (`enter_world::write_spelled_buff`, moved from `olympiad.rs`). Test `effect_icon_packets_tests.rs` `abnormal_status_update_writes_long_durations_as_an_optional_int`.
2. **Left (M): sub-level 0.** `ActiveBuff` carries no sub-level; enchanted buffs show their base icon. Needs the sub-level kept on the buff.

## ExAbnormalStatusUpdateFromTarget

1. **M: wrong filter, garbage time, no effector.** Java takes every in-use effect except toggles (no `isDisplayedForEffected` gate), `getTime()` (-1 for permanent) and `getEffectorObjectId()`; port `enter_world.rs:634` filtered on `displayed` but let toggles through, divided `u64::MAX` expiries into a huge number and wrote effector 0. **F** toggle check through `SkillData`, `remaining_secs`, `ActiveBuff.effector_oid`. Test `effect_icon_packets_tests.rs` `target_window_buffs_skip_toggles_and_name_their_caster`.

## RelationChanged

1. **M: always `SEND_ONE`, summons never included.** Java `Player.sendInfo`, `broadcastRelationChanged` and `updatePvPFlag` build `SEND_MULTI` with the player, its pet and servitors (an invisible player left out by `addRelation`); port `status.rs` had only `SEND_ONE`. **F** `relation_changed_multi` + `Relation`; `pvp::sendinfo_relation_changed` lists the summons, `broadcast_siege_relation` uses it both ways, `update_pvp_flag` sends the owner its summons' entries and each viewer `sendinfo_relation_changed`. Tests adjusted to the multi layout (`visibility_tests.rs` `clan_leader_crown_relation_sent_on_entering_view`, `zones_tests.rs` `siege_zone_broadcasts_attackable_relation_on_enter`, `siege_relation_carries_clan_leader_crown_bit`, `lobby_tests.rs`); new `servitor_tests/servitor.rs` `the_owners_relation_changed_lists_its_servitor`, `status.rs` `relation_changed_multi_lists_every_entry`.
2. **M: the pvp-flag relation was viewer-independent.** Port `pvp.rs` `update_pvp_flag` used `flag > 0 || reputation < 0` for everyone and left out the siege and war bits; Java `isAutoAttackable(player)` and `getRelation(player)` per viewer. **F** via `sendinfo_relation_changed`.
3. **Left (M): `sendInfo`'s reverse packet (`rc2`).** Java also sends the viewer's relation back to the subject; the port's mutual knownlist exchange covers both directions. Java's `rc2` lists the *subject's* summons with the viewer's relation (J).

## DoorStatusUpdate / StaticObjectInfo

1. **M: `isEnemy` always 0, cracks on any door, targetable variant never broadcast.** Java `Door.isEnemy` (residence door, siege zone active, HP shown), `getDamage` 0 unless the door has a castle or fort, and `broadcastStatusUpdate` sends the targetable `StaticObjectInfo` to a GM or for a residence door; port `door.rs:24,57` wrote 0, computed the grade for every door, and broadcast one packet. **F** `DoorSiege` resolved by `doors::door_siege` (the residence siege zone holding the door; active per `pvp::active_siege_residence`), per-viewer broadcast in `doors::broadcast_status`; the instance-door broadcast now goes through it (it duplicated the body). Tests `door.rs` `a_door_of_no_residence_has_no_damage_grade` (+ adjusted `the_damage_grade_walks_zero_to_six`), `zones_tests.rs` `a_castle_door_under_siege_is_an_enemy_with_cracks`.

## NpcInfo

1. **V: template speeds instead of live ones.** Java writes `getPAtkSpd()`/`getMAtkSpd()` and the movement/attack-speed multipliers, and gates `ATK_CAST_SPEED`/`SPEED_MULTIPLIER` on the live values; port `npc.rs:275-416` wrote the template's attack speeds and constant 1.0 multipliers, so a hasted, slowed or champion mob animated at its base cadence. **F** `NpcView.combat` (the NPC's `CombatStats`), `Speeds::client_move_multiplier`, `CombatStats::client_atk_speed_multiplier`. Test `npc.rs` `npc_info_reports_live_speeds_and_multipliers`.
2. **M: name/title block sizes in UTF-8 bytes.** Java `String.length()` counts UTF-16 units; port `Blocks` used `len()`. A non-ASCII name/title oversized its block. **F** (also for SummonInfo). Test `npc_info_sizes_names_in_utf16_units`.

## SummonInfo / ExPetInfo

1. **V: one packet for every viewer.** Java builds `SummonInfo(summon, viewer, value)` per recipient: `isAutoAttackable(viewer)` (the owner's) and `owner.getRelation(viewer)`; port wrote attackable 0 and relation 0. **F** `servitor::summon_info_packet(world, summon, viewer, value, animation)`, used by `broadcast_summon_info` and `visibility::send_summon_info` (which had duplicated the gathering).
2. **M: the value byte.** Java 0 for `sendInfo` and the spawn broadcast, 1 for status updates; port 2/1. **F**. Test `pet_packets.rs` `others_see_a_summoned_pet_as_ex_pet_info` (adjusted).
3. **M: status bit 0x01 was `isBetrayed`.** Java `isInCombat()`. **F** the summon's attack stance.
4. **M: owner state missing.** Java `PVP_FLAG`, `REPUTATION`, `TEAM` and `CLAN` are the owner's; port wrote flag 0 and none of the rest. **F**. Java's CLAN block swaps ally id and ally crest (J): the port writes them in order.
5. **M: `ABNORMALS`, `EQUIPPED`, live multipliers.** Java sends the summon's abnormal visuals, a pet's worn weapon/chest (`Pet.getWeapon/getArmor`) and the live multipliers; port none, and `move_multiplier`/1.0. **F**. Tests `npc.rs` `summon_info_carries_the_viewer_and_owner_state`, `summon_info_shows_a_pets_equipment`.
6. **M: `NAME` wrote the template name.** Java `getName()`; port sized the block with the pet's name but wrote `t.name`. **F**.
7. **J (port already right): `_masks[2] |= 0x10`.** Java's extra NAME bit is the NAME component itself; the size is counted once.

## Compared and found matching

`AbstractMaskPacket` (`network/masks.rs`, reversed bit order), `enums/UserInfoType`, `enums/NpcInfoType`, `enums/StatusUpdateType` (ids and block lengths), `ExUserInfoCubic`, `ExUserInfoInvenWeight`, `ExUserInfoEquipSlot`, `ExVitalityPointInfo`, `ExVitalityEffectInfo`, `ExAdenaInvenCount`, `ExRegenMax`, `ExChangeNpcState`, `ShortBuffStatusUpdate`, `NpcInfoAbnormalVisualEffect`, `ServerObjectInfo`, `PartySpelled` (row writer now shared, see AbnormalStatusUpdate 1); UserInfo's hero aura, noble level, SLOTS, vitality and speed blocks; CharInfo's cursed-weapon blanking.

## Not reached

- `FakePlayerInfo`: `EnableFakePlayers = False` on this dist and the fake-player templates are dropped at load (round 8); no writer.
- NPC water state and NPC invisibility (`NpcInfo` SWIM_OR_FLY=1, the invisible STEALTH entry) — not modelled.
- Summon water/fly and transformation blocks — not modelled.
- Aura skills' `-1` time in `AbnormalStatusUpdate` (`isAura()`) — operate types A5/A6 not distinguished on `ActiveBuff`.
- `UserInfo.isSubclassLocked` and the localisation pass (`MULTILANG_ENABLE`).
- NOPVPZONE compass code — no `NoPvPZone` on this datapack.
