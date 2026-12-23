# Parity audit 10: items and clicks a player meets first (handler-scripts batch 4)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `dist/game/data/scripts/handlers/` — `items/` (ItemSkills, ItemSkillsTemplate, ExtractableItems, Elixir, Appearance, Book, Bypass, MercTicket, FatedSupportBox, PaulinasSupportBox, RollingDice, NicknameColor, Maps, Calculator, SpecialXMas, CharmOfCourage, PetFood), `actions/click/` (all 10), `actions/user/` (SocialAction, SitStand, PrivateStore, RunWalk, BotReport, AirshipAction, TacticalSignTarget, TacticalSignUse), `actions/shiftclick/NpcShiftClick`, with the parts of `Npc.canTarget`, `network/clientpackets/DlgAnswer` and `serverpackets/ChairSit` they call. Port = `crates/gameserver/src`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise the reason it was left.

Line numbers on the port side are from before this pass. Nothing in this pass was compiled or run; the main agent builds and tests after the merge.

Units: `items/ItemSkills`, `items/ItemSkillsTemplate`, `items/ExtractableItems`, `items/Elixir`, `items/Appearance`, `items/Book`, `items/Bypass`, `items/MercTicket`, `items/FatedSupportBox`, `items/PaulinasSupportBox`, `items/RollingDice`, `items/NicknameColor`, `items/Maps`, `items/Calculator`, `items/SpecialXMas`, `items/CharmOfCourage`, `items/PetFood`, `actions/click/ArtefactClick`, `actions/click/DecoyClick`, `actions/click/DoorClick`, `actions/click/ItemClick`, `actions/click/NpcClick`, `actions/click/PetClick`, `actions/click/PlayerClick`, `actions/click/StaticObjectClick`, `actions/click/SummonClick`, `actions/click/TrapClick`, `actions/user/SocialAction`, `actions/user/SitStand`, `actions/user/PrivateStore`, `actions/user/RunWalk`, `actions/user/BotReport`, `actions/user/AirshipAction`, `actions/user/TacticalSignTarget`, `actions/user/TacticalSignUse`, `actions/shiftclick/NpcShiftClick`.

## 1. Item skills (`ItemSkillsTemplate`, `ItemSkills`)

Java `ItemSkillsTemplate.java:100-125` (the per-skill loop), `:201-260` (`checkReuse`) vs `game_loop/items/etc_item.rs:624` `use_item_skills`, `:727` (`check_skill_reuse`), `game_loop/items/item_reuse.rs:73` `send_remaining_message`.

1. **M: a skill still on reuse was refused with the cast path's message.** `checkReuse(playable, skill, item)` reads the skill's own timestamp and sends the same "There are $s2 sec. remaining in $s1's re-use time" family as the item reuse (hours/minutes/seconds), naming the item for a static skill and the skill otherwise, with no `ActionFailed`; then `isSkillDisabled` skips the skill silently. The port called the cast path's `check_skill_reuse`, which sends an `ActionFailed`, uses "$s1 is not available at this time" for a reuse of 3 s or less, and always names the skill. **F** the loop reads `Reuses` for the time left and sends `send_remaining_message` with `ItemName` (static) or `SkillName`, then skips on `is_skill_disabled`. `send_remaining_message` now takes the name as an `SmParam` (its one other caller passes `ItemName`). Test `a_static_item_skill_on_reuse_tells_the_seconds_left`.

## 2. Extractable items (`ExtractableItems`)

Java `ExtractableItems.java:76-235`, `:237-270` (`addItem`, `sendMessage`) vs `game_loop/items/etc_item.rs:873` `extract_item`.

1. **V: `RateExtractable` was ignored.** Java multiplies each product's min and max by `RatesConfig.RATE_EXTRACTABLE` and truncates to long; the port used the raw XML counts. **F** `(min as f64 * rate) as i64`, same for max. Test `an_extractable_pack_applies_the_rate_and_says_the_box_disappeared`.
2. **V: no "$s1 disappeared." for the box.** The box goes through `destroyItem(FEE, objectId, 1, player, true)`, whose `sendMessage = true` is that line; the port destroyed it silently. **F** `S1_DISAPPEARED` with the box's name after the destroy (not for `RESET_ITEMS`, which are kept). Same test.
3. **M: the obtained lines went out per roll, before the bag held everything, and never with the enchant level.** Java fills a `Map<Item, Long>` (one entry per item instance, a stackable product rolled twice is one entry with the sum) and only after every add sends one line per entry: `YOU_HAVE_OBTAINED_S2_S1` for a count above 1, else `YOU_HAVE_OBTAINED_A_S1_S2` (+enchant) for an enchanted item, else `YOU_HAVE_OBTAINED_S1`. The port sent `obtained_item_sm(item, amount)` per roll, so a non-stackable pair read "obtained 2" and a +7 shirt read plain. **F** `extracted` keyed by object id, messages after the loop. Tests `an_extractable_pack_applies_the_rate_and_says_the_box_disappeared`, `extractable_pack_item_splits_non_stackable_multi_count_capsule` (now expects two single lines for the two earrings).
4. **M: `extractableCountMin`/`Max` counted rolls, not item instances, and the "do not extract the same item" skip was missing.** Java's loop guards are `extractedItems.size()` (`== max` to stop, `< min` to re-roll), and on the re-rolling branch a product already in the map is skipped when the list has at least `max` entries. **F** both, on the instance map; the 1000-pass cap on the re-roll stays (it guards the single game thread against a list that cannot reach the minimum).

## 3. Book, PetFood, MercTicket

Java `Book.java:45-60`, `PetFood.java:50-100`, `MercTicket.java:100-122` vs `game_loop/items/etc_item.rs:342` `read_book`, `:459` `feed_mount`, `game_loop/siege/mercenaries.rs:146` `handle_confirm`.

1. **M: a book's page was item-bound.** Only the missing-file stub is `new NpcHtmlMessage(0, item.getId())`; the found page is a plain `new NpcHtmlMessage()` (item id 0), which the client closes on a button like any other page. The port sent the item id on both. **F** Test `a_book_opens_its_help_page_and_survives` (now checks the item id field).
2. **V: feeding a mount showed no animation, and a food with several skills was spent once.** `skills.forEach(useFood)`: per skill, a rider whose mount eats the item destroys one, broadcasts `MagicSkillUse(player, player, skillId, skillLevel, 0, 0)` and applies the skill; otherwise "$s1 cannot be used due to unsuitable terms". The port destroyed one item, sent no `MagicSkillUse`, and applied every skill. **F** the loop runs per skill. The pet branch (R2) matched. No test: no dist food carries two skills, and the broadcast needs a mount fixture the item tests do not build.
3. **M: a "no" next to another ticket did not say so.** The answer runs `isTooCloseToAnotherTicket` before it looks at the answer, so a decline in a crowded spot still hears "Positioning cannot be done here…". The port returned on a "no" first. **F** order swapped. Test `a_no_next_to_another_ticket_still_hears_it_is_too_close`. The port's extra `ActionFailed` on the ticket refusals is a difference without effect.

## 4. Clicks on players and summons (`PlayerClick`, `PetClick`, `SummonClick`, `TrapClick`, `DecoyClick`, `Npc.canTarget`)

Java `PlayerClick.java:53-114`, `PetClick.java:37-88`, `SummonClick.java:38-86`, `TrapClick.java:32-43`, `DecoyClick.java:32-43`, `Npc.java` `canTarget` (`isControlBlocked`, `isLockedTarget`) vs `game_loop/combat/target.rs:236` `handle_action`, `:284` (the locked-target check), `:379` (player branch), `:891` `interact_with_npc`.

1. **M: the locked-target refusal applied to NPC clicks only.** `PlayerClick`, `PetClick`, `SummonClick`, `TrapClick` and `DecoyClick` all refuse a taunted player's click on anything but the taunter with "Failed to change enmity". The port checked `Npc` targets only, so a taunted player could click away onto another player. **F** the check covers `Npc` and `Player` targets (summons, traps and decoys are `Npc` entities here); items, doors and static objects still escape it, as in Java. Test `a_locked_target_cannot_click_a_player`; the doc comment of `a_locked_target_cannot_click_a_different_npc`, which said the gate was NPC-only, is corrected.
2. **M: a confused or feared player could click NPCs and players.** `PlayerClick` and `Npc.canTarget` return false on `isControlBlocked()` (`PetClick`, `SummonClick`, `TrapClick`, `DecoyClick` do not ask). **F** an `ActionFailed` for a player target, or an NPC target that is neither a summon nor a trap.
3. **V: a second click on an attackable player did nothing.** `PlayerClick`'s interact branch sets `ATTACK` when `isAutoAttackable` (a flagged or PK player, a war enemy, a duel opponent), with the cursed-weapon level rule; the port only re-selected. **F** `start_attack_intent`, refused by `cursed_weapon_blocks_attack` as Java does. The non-attackable branch's `FOLLOW` is left: the port has no player follow intention (the `ActionFailed` goes out).
4. **V: another player's pet or servitor opened the NPC chat path.** In Java a summon is not an `Npc`: `PetClick` attacks it when `isAutoAttackable` (its owner is), walks up beyond 150, and otherwise does nothing; `SummonClick` attacks it or sends `ActionFailed` and follows. The port's `interact_with_npc` treated someone else's summon as an NPC (chat window, first-talk listeners). **F** a branch after the own-summon one. `SummonClick`'s `FOLLOW` is left, as above.

## 5. Clicks on NPCs (`NpcClick`, `ArtefactClick`)

Java `NpcClick.java:59-150`, `ArtefactClick.java:43-61` vs `game_loop/combat/target.rs:891-1030` `interact_with_npc`.

1. **V: towers, flags and other attackable non-monsters were talked to, and a corpse was attacked.** `NpcClick` attacks when `target.isAutoAttackable(player) && !isAlikeDead()`, and an auto-attackable corpse gets nothing. The port tested `template.is_auto_attackable()` (monsters) or an attackable siege guard, and checked whether the *clicker* was dead. Siege flags, towers under siege, Block Checker blocks, UC towers and doppelgangers fell through to the chat path. **F** `is_auto_attackable(world, player, npc)` (the full rule the attack path uses) and `is_alike_dead(npc)`. Test `a_dead_monster_is_not_attacked_on_click`.
2. **V: talking did not turn the player to the NPC or end a walk.** Inside the interaction distance Java sends `MoveToPawn(player, npc, 100)` to the clicker (not at the Mystic Tavern globe 34200, not while seated), sets `ACTIVE` for a moving player and `stopMove` when the NPC moves. **F** the `MoveToPawn` to the clicker, then `stop_movement` when either is moving. The NPC's `onRandomAnimation` on talk is left: Folk carry no `NpcAi` throttle to drive it.
3. **M: an artefact (the castle's holy artefact) opened a chat window.** `ArtefactClick` only selects, and walks up when out of reach; nothing happens next to it. **F** an `Artefact` branch before the attack/talk logic. Test `an_artefact_click_opens_no_window`.

## 6. Doors and static objects (`DoorClick`, `StaticObjectClick`, `DlgAnswer`)

Java `DoorClick.java:40-100`, `DlgAnswer.java:192-207`, `StaticObjectClick.java:36-80` vs `game_loop/combat/target.rs:496-530` (door branch), `:535` `read_static_object`, `game_loop/combat/intent.rs` `player_interact_think`, `game_loop/client/dispatch.rs:1601` `dispatch_dlg_answer`.

1. **V: clan halls and fortresses had no door confirm.** On a second click on a door nobody may attack, a member of the clan owning the door's clan hall, or the fortress (door openable by skill, no siege running), is asked "Would you like to open the gate?" (1140) or "… close the gate?" (1141), from within 250 or after walking up; `DlgAnswer` takes the `DoorRequestHolder` and opens or closes the door if it is still the target. None of it was ported. **F** `door_click_interact` (the owner checks, the walk-up, the `DoorRequest` component, the `ConfirmDlg`), the arrival re-dispatch in `player_interact_think`, `answer_door_request` claimed by message id after the mercenary claim (Java's `OnPlayerDlgAnswer` listener runs first), `sm_ids` 1140/1141. Tests `a_clan_hall_owner_is_asked_to_open_the_gate_and_a_yes_opens_it`, `an_outsider_gets_no_gate_question`.
2. **M: the door attack ignored z only for the attack.** Java selects on the first click and, on the second, attacks only when auto-attackable and within 400 z, doing nothing otherwise; the port's single condition fell back to re-selecting. **F** restructured into select / attack / owner confirm, as in Java.
3. **M: a missing signboard page sent an empty window.** Java fills "Signboard is missing:<br>data/html/signboard/…". **F**

## 7. NpcShiftClick

Java `NpcShiftClick.java:50-215` vs `game_loop/combat/target.rs:420-450`, `game_loop/admin/npc_info.rs`, `game_loop/npc/view.rs`.

1. **M: the player-facing NPC view opened on a dead NPC.** Under `AltGameViewNpc`, `NpcViewMod.sendNpcView` runs only `if (!npc.isDead())`; the target is still set. **F**

## 8. User actions (`SitStand`, `SocialAction`)

Java `SitStand.java:40-90`, `SocialAction.java:60-103`, `:330-358` vs `game_loop/character/sit_stand.rs:121` `use_sit`, `game_loop/client/actions.rs:291` `use_social`, `game_loop/social/couple_action.rs:72` `idle`.

1. **V: a player could not sit on a throne or bench.** `useSit`: a standing, unmounted player whose target is a type-1 `StaticObject` within 150 gets `ChairSit(player, staticObjectId)` (0xED) to itself, `sitDown`, then the same packet broadcast. 117 such objects on this dist. The port did not have it. **F** the branch, `server_packets::chair_sit` and `opcodes::CHAIR_SIT`. Test `sitting_with_a_throne_targeted_sends_chair_sit`.
2. **M: Show Off skipped its info refresh when the emote was refused.** `useSocial` returns `true` whenever the player is not fishing, even when `canMakeSocialAction()` refuses; Show Off then calls `broadcastInfo()`. Quirk kept. **F** `use_social` returns `true` outside fishing.
3. **M: a couple action could be asked of a seated player.** Java requires both players' intention to be `IDLE`; seated is `REST`. The port's idle test looked at orders and movement only. **F** `idle` also requires `!is_resting`.

## Compared and found matching

- `ItemSkills`: the Olympiad gate, then `ItemSkillsTemplate`. `ItemSkillsTemplate` otherwise: the pet gate, the item reuse, the `EXTRACT_ITEM` bag check, `withoutAction`/immediate trigger vs `useMagic`, the consume rule (`checkConsume`), `SKILL_REDUCE_ON_SKILL_SUCCESS`.
- `Elixir` (the level gate), `Bypass` (`data/html/item/<id>.htm`), `Maps`, `Calculator`, `SpecialXMas` (the window packets), `NicknameColor` (the colour list and the title prompt), `CharmOfCourage` (the level/grade table and the use), `RollingDice` (flood gate, the roll, the broadcast and the drop point), `FatedSupportBox` (the class branches and the item ids), `PaulinasSupportBox` (ids and branches; the arrows/bow message order differs with no effect; F155/F156 are the documented deviations), `Appearance` (the stone window; the port's dispatch returns `true` on refusals where Java returns `false`, with no effect as the stones have no reuse).
- `PetFood`'s pet branch, `MercTicket`'s use-time checks (owner, siege, limit, distance, the prompt).
- `ItemClick` (the mercenary ticket refusal, the pick-up walk, the flying gate), `TrapClick`, `StaticObjectClick` (the type 0 map and type 2 signboard pages), `PlayerClick`'s store walk-up, `PetClick`/`SummonClick` for the owner.
- `PrivateStore` (the sell/buy/package actions and their refusals), `RunWalk`, `BotReport`, `TacticalSignTarget`, `TacticalSignUse`, `AirshipAction`, `SocialAction`'s social id table and the couple-action checks.
- `NpcShiftClick`'s GM window (the fields; the stat-cell number formatting was not compared cell by cell).

## Not reached

- `DecoyClick`: no reachable skill summons a `Decoy` template on this dist (see `skills/effects/summoning.rs`).
- `ItemClick`'s refusal also sets the target and `IDLE`; the port's target model is creature-only, so only the message goes out.
- `PlayerClick`'s and `SummonClick`'s `FOLLOW` (no player follow intention in the port), `NpcClick`'s `PLAYER_MOVEMENT_BLOCK_TIME` (`NpcTalkBlockingTime = 0`) and the fake-player follow (no fake players).
- Outside this batch, noticed on the way: `Action.runImpl`'s `player.onActionRequest()` (spawn protection end) is not called from `handle_action`; it belongs to the `Action` packet audit.
