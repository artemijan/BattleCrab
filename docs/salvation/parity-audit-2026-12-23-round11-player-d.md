# Parity audit 11: `Player` lines 12000-end and `deleteMe` (core-model batch 8)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/model/actor/Player.java` lines 12000-15366, with `deleteMe` (`:11718-12126`, which the batch names) and the parts of `Disconnection.storeAndDelete`, `SiegeZone.onEnter`/`onPlayerLogoutInside`, `Transform.onTransform`, `SellBuffsManager.startSellBuffs` and `FameTask` they call. Port = `crates/gameserver/src`: `game_loop/net/persistence.rs`, `game_loop/clans/mod.rs`, `game_loop/social/chat/mod.rs`, `game_loop/helpers/send.rs`, `network/enter_world.rs`, `game_loop/space/visibility.rs`, `game_loop/commerce/private_store.rs`, `game_loop/commerce/sell_buffs.rs`, `game_loop/siege/mod.rs`, `game_loop/space/falling.rs`, `game_loop/skills/effects/souls.rs`, `game_loop/skills/effects/mod.rs`, `game_loop/combat/death/shilens_breath.rs`, `game_loop/combat/damage_message.rs`, `game_loop/character/{bookmarks,faction,monster_book,luck,training_camp}.rs`, `game_loop/items/{conditions,item_lock}.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise the reason it was left.

Line numbers on the port side are from before this pass. Nothing in this pass was compiled or run; the main agent builds and tests after the merge. The new tests are in `game_loop/tests/player_part4_tests.rs`, plus one each in `falling_tests.rs`, `siege_schedule_tests.rs` and `clans_tests/membership.rs`.

Skipped as compared before: fishing (round 4), `checkPlayerSkills`/`deacreaseSkillLevel` (round 2), `checkBirthDay` (round 9), the recommendation counters and `RecoGiveTask` (round 10).

## 1. Logging out (`deleteMe`)

Java `Player.java:11718-12126` vs `game_loop/net/persistence.rs:11` `store_and_remove_player`.

1. **M: a snoop outlived the logout.** `deleteMe` runs `player.removeSnooper(this)` for everyone the leaver snoops and `player.removeSnooped(this)` for every GM snooping the leaver. The port kept both lists, so a GM who logged out stayed in the target's `snoop_listeners` and, back under the same object id, heard the target's chat again without asking; a target who left stayed in the GM's `snooped`. **F** `social::chat::on_player_leave_world` takes both halves apart. Test `logging_out_ends_both_sides_of_a_snoop`.
2. **M: the clan's online count was not resent.** `if (_clanId > 0)` Java sends `PledgeShowMemberListUpdate` to the others and then `ExPledgeCount(clan)` to every member still online. The port sent the update only, so the members' online counter kept the leaver until the next login. **F** in `clans::on_leave_world`, the leaver left out of the count (Java has already cleared its `ClanMember` player). Test: the logout half of `clans_tests::membership` now checks the count.
3. Left: `zone.onPlayerLogoutInside` (only `SiegeZone` overrides it: a non-owner standing in a siege zone is sent to town). `Disconnection.storeAndDelete` runs `storeMe()` before `deleteMe()`, and nothing in `deleteMe` stores the position again, so the teleport never reaches the database; the next login finds the character where it was saved. Nothing to port.
4. Left: `removeSkill(WYVERN_BREATH)` when flying (already documented as dead in `admin/mounts.rs`: no path grants 4289), `getEffectList().stopAllToggles()`/`stopAllPassives()`/`stopAllOptions()`, `getVariables().saveNow()`, `_inventory.deleteMe()` and the warehouse/freight `deleteMe`, `clearRefund()`: the port's components go with the despawn, and the character save already ran.

## 2. The skill window (`getSkillList`)

Java `Player.java:12710-12775` vs `network/enter_world.rs:315` `skill_list`, `game_loop/helpers/send.rs:111` `skill_list_packet`.

1. **V: the alchemy recipes showed in the skill window.** `getSkillList` skips `SkillTreeData.isAlchemySkill(id, level)`: Ertheia's conversions (Windy Healing Potion 17920, Alchemy Cube 17943, …) are listed by `ExAlchemySkillList` only. The port listed them as passives on Alt+K. **F** Test `alchemy_skills_stay_off_the_skill_list`.
2. **V: a transformed player's window kept every active skill.** With `isTransformed() && !_transformSkills.isEmpty()`, Java lists only the skills that `allowOnTransform()` (the passives: `isPassive()`) plus the transform skills, which include the collection skills the player knows (`Transform.onTransform`). The port listed the whole book. **F** `transform_skill_ids`: the ids in `TransformGrantedSkills` plus the known collect-tree skills; none while the form's skills are withheld (`ChangeBody`). Test `a_transformed_player_lists_passives_and_the_forms_skills`.
3. Left: the revelation-skill re-adds inside `getSkillList` (`addSkill(REVELATION_SKILL_*, false)` for the main or dual class while transformed). They are passives the book already holds, so the re-add changes nothing. Also left, outside this batch: `Transform.onTransform`'s collection skills are not granted as transform skills, so `RequestMagicSkillUse`'s `hasTransformSkill` gate still refuses them in a form without weapon stats (Transform audit, core-model batch 12). Fixed in round 13: `transform_skill_ids` adds the known collect-tree skills (parity-audit-2026-12-23-round13-skill-objects §4).

## 3. A player coming into view (`sendInfo`)

Java `Player.java:13247-13330` vs `game_loop/space/visibility.rs:143` `send_char_info_with`.

1. **V: a store opened earlier showed no title to newcomers.** `sendInfo` follows the `CharInfo` and relations with the store's message by type: `PrivateStoreMsgSell`, `ExPrivateStoreSetWholeMsg`, `PrivateStoreMsgBuy` or `RecipeShopMsg`. The port broadcast the title once, when the store opened, so anyone who walked up, logged in or teleported in later saw a store without its sign. **F** `private_store::store_msg_for_viewer`, sent on the appearing paths only (`broadcastCharInfo`, the port's `refresh_char_info`, sends no title in Java either). Test `a_newcomer_reads_an_open_stores_title`.
2. **M: a buff seller's title was not kept.** `SellBuffsManager.startSellBuffs` sets `getSellList().setTitle(title)` and `setPackaged(true)`, which `sendInfo` then reads; the port only broadcast it. **F** the title and the packaged flag go on the `PrivateStore` component. No new test (the sell-buffs window needs the voiced command path).
3. **M: a transformed player was drawn once.** `if (isTransformed()) player.sendPacket(new CharInfo(...))` a second time ("Required for showing mount transformations to players that just entered the game"). **F** on the appearing paths, with the same variant as the first. No new test.
4. Left: the `rc2` half (the viewer's relation to the subject, sent to the subject, with Java's `_pet` typo for the viewer's summons): when two players meet, each one's `sendInfo` runs for the other (the port's `on_enter_world` and region change send `CharInfo` both ways), so each already gets the other's relation.

## 4. The siege fame task (`startFameTask`)

Java `Player.java:12291-12316`, `SiegeZone.onEnter`, `FameTask` vs `game_loop/siege/mod.rs:349` `arm_fame_task`.

1. **M: every participant earned siege fame.** `startFameTask` returns with `EnableFameSystem` off, or when `getLevel() < 40 || getPlayerClass().level() < 2`. The port armed the task for any registered participant in the zone. **F** both gates, `EnableFameSystem` added to the `Player.ini` config (default True, as on the dist). Test: `a_participant_standing_in_the_siege_zone_earns_fame_until_they_leave` now builds a level-40 Gladiator and checks that level 39 and a first-class character get no task.

## 5. Falling (`isFalling`)

Java `Player.java:13708-13774` vs `game_loop/space/falling.rs:218` `falling_damage_tick`.

1. **M: the landing after a teleport could cost HP.** The damage task tests `!isInvul()`, and `Player.isInvul()` is `_isInvul || _isTeleporting || isTeleportProtected()`. The port read the GM flag alone, so a teleport that put the client's Z above the server's charged fall damage during the teleport protection. **F** through `damage_message::is_invul`. Test `the_teleport_protection_spares_a_fall`.

## Compared and found matching

- `getInventoryLimit`, `getWareHouseLimit`, `getPrivateSellStoreLimit`/`getPrivateBuyStoreLimit`, `getDwarfRecipeLimit`/`getCommonRecipeLimit` (Java adds `getValue(stat, 0)` to the base, the port finalizes with the base; the same for the dist's add-only `EnlargeSlot` data).
- Souls (`increaseSouls`, `decreaseSouls`, `clearSouls`, the 10-minute `ResetSoulsTask`), charges (`setCharges`, `decreaseCharges`, `clearCharges`, `ResetChargesTask`), `FocusSouls`.
- Shilen's Breath (`calculateShilensBreathDebuffLevel`, `increase`/`decrease`/`setShilensBreathDebuffLevel`, F38 and F96 kept).
- `sendDamageMessage` (Player arm; Java's `miss` is false at every caller), `checkItemRestriction` (the cloak `return`, the enchanted wording), `getKnownSkill` while transformed.
- The teleport bookmarks (`teleportBookmarkCondition`'s order and messages, `Add`/`Modify`/`Delete`/`Go`, F44 kept), `isAllowedToEnchantSkills`, `canMakeSocialAction`, `setPcCafePoints`' cap, `isVisibleFor`'s party arm, `getWorldChatPoints`.
- `isInventoryUnder80`/`Under90`, the request family (`hasItemRequest`, `isProcessingItem`, `removeRequestsThatProcessesItem`), `isBlockedFromDeathPenalty`.
- Faction points (`getFactionLevel`, `addFactionPoints`, F211 progress kept), the monster book (`updateMonsterBook`, `rewardMonsterBook`, F261 kept), `tryLuck` (all four Java callers are ported; the module comment saying otherwise was corrected), the training-camp holder (`isInTraingCamp` never true, as `summoning.rs` documents).
- `deleteMe`'s other steps: block checker and the other arenas, matching room and waiting list, party, the active requester and trade, friends, mentoring, servitors and cubics, the combat flag, Olympiad, instance, airship/shuttle, autosave removal, the clan member's contribution.

## Not reached

- Mount feeding (`startFeed`, `setCurrentFeed`, `isHungry`, `storePetFood`), the mount branch of `getCollisionRadius`/`Height`, `enteredNoLanding`/`exitedNoLanding`.
- `isSilenceMode(playerObjId)` and `addSilenceModeExcluded`: `SilenceModeExclude` is off on the dist and the port keeps no exclusion list (`chat/mod.rs` says so).
- `sendDamageMessage`'s `OlympiadGameManager.notifyCompetitorDamage` (R22 in docs/PLAN_SALVATION.md).
- `sendInventoryUpdate`/`sendItemList`/`updateAdenaAndWeight`'s 100/250/800 ms debounces, `stopAllTasks` one by one, `getAttendanceInfo`/`setAttendanceInfo` (VIP attendance is out of scope, SCOPE.md), `setLang`/`getHtmlPrefix` (multilingual off), the ability and prime points, `getPlayerSide`.
- `canAttackCreature` (no caller in Java).
