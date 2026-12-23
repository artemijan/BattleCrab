# Parity audit 10: `Player` lines 1-4000 and `PlayerStat` (core-model batch 5)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/model/actor/Player.java` lines 1-4000 and `model/actor/stat/PlayerStat.java` (762 lines), with the parts of `PlayableStat` (`addExp`, `removeExp`, `removeExpAndSp`, `addSp`), `Player.broadcastReputation` (`:6922`) and `SystemMessageId` they call. Port = `crates/gameserver/src`: `game_loop/items/equip.rs`, `game_loop/combat/pvp.rs`, `game_loop/combat/death/progression.rs`, `game_loop/character/inventory.rs`, `game_loop/character/vitality.rs`, `game_loop/character/reco.rs`, `game_loop/character/player_info.rs`, `game_loop/stats/weight.rs`, `game_loop/skills/expertise.rs`, `game_loop/space/zones.rs`, `model/inventory.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise the reason it was left.

Line numbers on the port side are from before this pass. Nothing in this pass was compiled or run; the main agent builds and tests after the merge. The tests are in `game_loop/tests/player_part1_tests.rs`.

Skipped as compared before: `sitDown`/`standUp`, `setPlayerClass`, `setActiveClass`, `rewardSkills`, `setHero`, `PlayerStat.addLevel`.

## 1. Putting items on and taking them off (`useEquippableItem`)

Java `Player.java:2337-2520` vs `game_loop/items/equip.rs:62` `use_equippable_item_now`.

1. **V: equipping and unequipping said nothing.** Java sends "You have equipped your $s1." (SM 49, or 368 `+$s1 $s2` for an enchanted item) right after the equip and "$s1 has been unequipped." (417 / 1064) before the unequip. The port's click path had neither; only the side paths (disarmor, convert, crystallize) used `send_equip_line`. **F** the lines go out between the move and the packets `finish_equip_change` sends. Test `equipping_and_taking_off_say_so`.
2. **V: agathions had none of their lines.** Into an empty first agathion slot Java sends "$s1's power was unlocked…" (4522/4529) then "$s1 was summoned as a Primary Agathion." (4521/4528); with the first slot taken, "Only $s1's Unique Ability becomes active." (4524/4531) then "…summoned as a Secondary Agathion." (4523/4530); taking one off is "$s1's power was sealed." (4525/4532) in place of "unequipped". **F** `send_equip_lines`, `send_unequip_line`, ten `sm_ids` added. **J** the plain (unenchanted) secondary branch sends the enchanted id 4530 with only the item name; the port sends 4523, which is what the other three branches show Java means. Test `agathions_are_primary_then_secondary_and_sealed`.
3. **M: an equip that found no slot was silent.** `else sendPacket(NO_EQUIPMENT_SLOT_AVAILABLE)` when `equipItemAndRecord` left the item off: a full agathion or talisman run (`UseItem` only refuses an empty one), or `//use_item`. **F** Same test.
4. **M: `ExStorageMaxCount` was not resent when the item changed the bag size.** `if (getInventoryLimit() != oldInvLimit) sendStorageMaxCount()`. **F** No new test: no item on the dist changes `InventoryNormal` that a test could wear without its set.
5. Left: `abortAttack()`. `UseItem` passes `true` only when no swing is in flight (`attackEndTime <= now`, or after a cast), and the port queues an equip clicked mid-swing the same way (`use_equipable_item`'s `PendingEquip`), so there is never an attack for it to abort. Java's second, delayed `ExUserInfoEquipSlot` stays omitted, as `finish_equip_change` already documents.

## 2. Reputation and the PvP flag (`setReputation`, `updatePvPFlag`, `PlayerStat.addExp`)

Java `Player.java:2159-2193` (`setReputation`), `:6922-6957` (`broadcastReputation`), `:1838-1905` (`updatePvPFlag`), `PlayerStat.java:78-104` (`addExp`) vs `game_loop/combat/pvp.rs:1037` `set_reputation`, `:635` `update_pvp_flag`, `game_loop/combat/death/progression.rs:319` `reduce_karma_for_exp`.

1. **V: a reputation change did not reach onlookers' relation.** `setReputation` ends in `broadcastReputation`: `broadcastUserInfo`, then a `RelationChanged` to every visible player, which carries the reputation and whether the player may now be attacked without Ctrl. The port broadcast UserInfo only, so a player who had just gone PK (or worked their karma off) kept their old attackability on other clients. **F** `send_relation_to_viewers`, the loop `update_pvp_flag` already had, now shared by both. Test `karma_worked_off_by_exp_is_announced`.
2. **V: karma worked off by experience changed silently.** `PlayerStat.addExp` calls `player.setReputation(...)`, so the player reads "Your reputation has been changed to $s1." and onlookers get the relation; the port wrote `reputation` directly. **F** through `set_reputation`. Same test.
3. **M: an active siege zone did not stop the karma redemption.** The gate is `isInsideZone(ZoneId.PVP)`, which a running siege's zone sets as well as an arena; the port checked the arena half only. **F** `inside_pvp_zone`. No new test: it needs a running siege.
4. Left: `setReputation`'s guard wake (`forEachVisibleObject(Guard)`: an IDLE guard goes ACTIVE when a player turns PK). The port's NPC AI has no idle intention (`NpcIntention` starts at `Active`), so the guards are already scanning.
5. Left: the relation loop's `isVisibleFor(player)` filter for a hidden GM, as before this pass: `relation_packet` already leaves the hidden player out, so only its summons' entries reach onlookers.

## 3. Weight and expertise (`refreshOverloaded`, `refreshExpertisePenalty`, `getWeightPenalty`)

Java `Player.java:2215-2336` vs `game_loop/stats/weight.rs:153` `refresh_weight_penalty`, `:342` `current_penalty`, `game_loop/skills/expertise.rs:74`.

1. **M: the overloaded mark weighed the load less the weight bonus.** Java bands on `getCurrentLoad() - getBonusWeightPenalty()` but sets `setOverloaded(getCurrentLoad() > maxLoad)` on the whole load. **F**
2. **M: the penalty was re-applied when only the overloaded mark moved.** Java does everything inside `if (_curWeightPenalty != newWeightPenalty)`. **F** No new test for 1-2: the mark has no reader outside the component (the gates read `is_overloaded` live).
3. **M: `getWeightPenalty()` for the TvT and commission gates ignored the weight-limit bonus.** `current_penalty` banded the raw load where `refreshOverloaded` subtracts `getBonusWeightPenalty()`. **F**
4. Left: Java's `sendSkillList()` after an expertise change. The port applies the 6209/6213 penalties as passive pumps outside the skill book, so the skill list cannot show them; `EtcStatusUpdate` carries the penalty icons. The arithmetic (armor counted per piece, weapon by grade gap, arrows and bolts skipped, the rune bonus) matches.

## 4. Adena and the add/destroy family (`addAdena`, `reduceAdena`, `addItem`, `destroyItem*`)

Java `Player.java:3370-3473`, `:3608-3780`, `:3781-3940` vs `game_loop/character/inventory.rs:387` `add_inventory_item_inner`, `:628` `reduce_adena`, `:718` `destroy_item_by_item_id`, `game_loop/items/equip.rs` `destroy_with_message`.

1. **M: adena gains were not held to `MaxAdena`.** `addAdena` trims `count` to `MAX_ADENA - getAdena()` and adds nothing to a full purse. The port has no single `addAdena`; every gain goes through `add_inventory_item_inner`. **F** the cap is applied there. Test `adena_gains_stop_at_max_adena`. Left: the "You have failed to earn $s1 adena." and "You have exceeded your out-of-pocket adena limit." lines, which belong to `addAdena`'s callers with `sendMessage` and would need each call site.
2. **M: destroying adena by id used the generic lines.** `destroyItemByItemId(ADENA_ID)` is `reduceAdena`: "You do not have enough adena." when short and "$s1 adena disappeared." when taken. **F** Test `destroy_by_item_id_adena_and_all`.
3. **M: a negative count did not mean "all".** `removeCount = count < 0 ? itemCount : count`. **F** Same test.

## 5. Experience, SP and vitality (`PlayerStat`)

Java `PlayerStat.java:78-330`, `:540-700`, `PlayableStat.java:108-165` vs `game_loop/combat/death/progression.rs:116` `add_exp_and_sp`, `:277` `add_exp`, `:385` `remove_exp_and_sp`, `game_loop/character/vitality.rs`, `model/inventory.rs` `OpenSlots::of_player`.

1. **V: `//remove_exp_sp` delevelled at any level, floored exp at 0 and said nothing.** `PlayerStat.removeExpAndSp(exp, sp, true)` runs `removeExp`, which keeps the level when `Delevel` is off or the level is at or under `DelevelMinimum` (85 on the dist: below it, the loss stops at the level's threshold) and never takes the last point of exp, and then sends "Your XP has decreased by $s1." and "Your SP has decreased by $s1." with the amounts asked for. **F** `remove_exp_and_sp` takes Java's `sendMessage`: `//remove_exp_sp` passes true, the recipe's EXP cost (Java `removeExp`) and Theorn's SP price (Java `setSp`) pass false. Test `remove_exp_and_sp_keeps_the_level_under_delevel_minimum`.
2. **M: a recipe's EXP cost delevelled under `DelevelMinimum`.** Java `RecipeHolder` calls `removeExp`, with the same clamp. **F** by 1.

## 6. Elsewhere in lines 1-4000

1. **M: an arena overlapped by a peace zone showed the PVP compass.** `revalidateZone` tests `isInsideZone(ZoneId.PVP)`, false where `PEACE` is also set, so it reads PEACEZONE; the port tested the arena bit alone (`game_loop/space/zones.rs:401`). **F** No new test.
2. **M: raid points had no ceiling.** `increaseRaidbossPoints` → `setRaidbossPoints` holds them to 0..=2 000 000 000; the port added unchecked (`game_loop/combat/death/resurrect.rs:509`) and could overflow. **F** No new test.

## Compared and found matching

- `getRelation` (`player_info::relation_to`, the party slot bits, `siege_relation_bits`, `clans::war_relation_bits`, the Block Checker part), `isSiegeFriend`, `isRegisteredOnThisSiegeField`, the siege state/side fields.
- `startPvPFlag`/`stopPvPFlag`/`updatePvPFlag`: the StatusUpdate to self and onlookers, the owner's summons, the per-viewer relation (the `RelationCache` de-dup skipped, as documented).
- `setPkKills`, `setPvpKills`, `setFame` (`siege::set_fame_clamped`, `MaxPersonalFamePoints`), `increaseClanContribution`, the recommendation counters (`incRecomHave`, `decRecomLeft`, `setRecomHave`/`setRecomLeft` 0-255, `giveRecom`), `create`'s 20 recommendations.
- Quest-state storage (`getQuestState`/`setQuestState`/`delQuestState` keyed by quest name), `processScriptEvent` (last folk NPC in range, else the last quest NPC), `getClanCrestId`, `getClanCrestLargeId`, `isCastleLord`.
- `refreshOverloaded`'s bands (500/666/800/1000 per mille), `//diet`, the 4270 passive; `refreshExpertisePenalty`'s arithmetic and the `ExpertisePenalty` config gate.
- `reduceAdena`, `destroyItem` by object id and by instance (`INCORRECT_ITEM_COUNT_2`, the disappear lines), `reduceBeautyTickets` (the beauty shop's `destroy_item_by_item_id`: same messages), `addItem(itemId)`'s over-capacity drop (`add_item_dropping_overflow`).
- `PlayerStat.addExp` (the `canGainExp` access gate, the karma formula and its cursed-weapon and GM exemptions), `addExpAndSp` (vitality and skill bonuses, the fishing rod multipliers, the pet's share taken from the owner's, the three-way message), `addSp` (the `MaxSp` ceiling).
- Vitality: `getVitalityPoints`, `setVitalityPoints(value, quiet)` (the decrease line is the operator's kept deviation), `updateVitalityPoints` (lucky, consume rate, gain/lost rates), `getExpBonusMultiplier`/`getSpBonusMultiplier`, `getVitalityExpBonus` (F29 kept).
- `getTalismanSlots`, `getBroochJewelSlots`, `getAgathionSlots` (the before-enter-world maxima 6/6/5), `canEquipCloak` (F30 kept); the subclass-aware exp/level/SP getters (the port holds the active class's values on the player).

## Not reached

- `findFistsWeaponItem`: the unarmed weapon template (attack speed 325, range 40, random damage) the stat formulas read when no weapon is held.
- `regiveTemporarySkills`, `giveAvailableSkills`, `giveAvailableAutoGetSkills`.
- The recipe book (`registerCommonRecipeList`/`registerDwarvenRecipeList`/`unregisterRecipeList` and their DB writes), the shortcut and macro wrappers, `transferItem`, `addItem(Item)`'s cursed-weapon and combat-flag branches, `addAncientAdena`/`reduceAncientAdena`.
- `getRace`'s `PLAYER_RACE` variable (Balthus Knights' creation race) and `getBaseTemplate`'s original class.
- `PlayerStat.onRecalculateStats`' 50 ms debounce and `setStartingExp` (`EnableBotReportButton` off).
- The `Player` fields block (lines 1-860) beyond the ones the methods above read.
