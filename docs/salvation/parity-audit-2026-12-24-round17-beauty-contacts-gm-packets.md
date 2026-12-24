# Parity audit 17: beauty shop, nicknames, contacts, petitions, GM packets (network batch 13, first half)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/network/`: `clientpackets/{RequestShowBeautyList,RequestRegistBeauty,RequestShowResetShopList,NotifyExitBeautyShop,RequestChangeNicknameColor,RequestResetNickname,RequestExAddContactToContactList,RequestExDeleteContactFromContactList,RequestExShowContactList,RequestPetition,RequestPetitionCancel,RequestPetitionFeedback,RequestGMCommand,RequestGmList,SendBypassBuildCmd,SnoopQuit}.java`, `serverpackets/{ExBeautyItemList,ExShowBeautyMenu,ExResponseBeautyList,ExResponseBeautyRegistReset,ExResponseResetList,ExRequestChangeNicknameColor,NicknameChanged,ExShowContactList,ExConfirmAddingContact,PetitionVotePacket,Snoop,GMViewCharacterInfo,GMHennaInfo,GMViewItemList,GMViewPledgeInfo,GMViewWarehouseWithdrawList,GmViewQuestInfo,GMViewSkillInfo,AdminForgePacket,ExServerPrimitive}.java`, `ServerPackets.java`, with what they call (`ContactList`, `PetitionManager.submitPetition`, `AdminData.sendListToPlayer`, `AdminCommandHandler.onCommand`, `Player.{getSkillList,getAllActiveQuests,reduceBeautyTickets,broadcastTitleInfo,broadcastSnoop}`, `Item.isAvailable`). Port = `crates/gameserver/src`: `game_loop/character/{beauty_shop,nickname}.rs`, `game_loop/social/contacts.rs`, `game_loop/moderation/petition.rs`, `game_loop/admin/{mod,pforge,items,editchar}.rs`, `game_loop/social/chat/mod.rs`, `game_loop/client/dispatch.rs`, `game_loop/helpers/send.rs`, `network/server_packets/{beauty,npc,friend,chat,gm_view,clan,movement,opcodes}.rs`, `network/enter_world.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise the reason it was left.

The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round17_beauty_contacts_gm_packets_tests.rs`. None of the units was marked not ported.

## 1. Beauty shop

Java `RequestShowBeautyList`, `RequestRegistBeauty`, `RequestShowResetShopList`, `NotifyExitBeautyShop`, `ExBeautyItemList`, `ExShowBeautyMenu`, `ExResponseBeautyList`, `ExResponseBeautyRegistReset`, `ExResponseResetList` vs `game_loop/character/beauty_shop.rs`, `network/server_packets/beauty.rs`.

1. Compared byte for byte and matching: all five server packets (opcodes FE:0x179/0x134/0x135/0x136/0x137; `ExResponseBeautyRegistReset` writes hair, face, colour in that order; `ExResponseResetList` the appearance's own look; `ExBeautyItemList`'s leading 0 per hair/face row and hair id per colour row, `Limit` 1).
2. Compared and matching: the price walk, the failure answers (CHANGE/FAILURE plus the face list; RESTORE/FAILURE alone), the adena and ticket checks and their messages (`reduceAdena`, `reduceBeautyTickets` → `INCORRECT_ITEM_COUNT_2` / "S1 disappeared"), the three variables set or removed, `NotifyExitBeautyShop`'s UserInfo broadcast.
3. Kept: PLAN F153 (a race and sex with no list is refused, where Java throws) and F154 (the colour already worn on an unchanged hair is not charged again).

## 2. Nicknames

Java `RequestChangeNicknameColor`, `RequestResetNickname`, `ExRequestChangeNicknameColor`, `NicknameChanged` vs `game_loop/character/nickname.rs`, `network/server_packets/npc.rs`.

1. Compared and matching: the ten colours and the index bound, the `NicknameColor` handler check, `destroyItem(…, 1, …, true)`, the 20-unit title truncation (`Player.setTitle`), `broadcastUserInfo`; the reset's `0xFFFF77`, empty title and `broadcastTitleInfo` (UserInfo plus `NicknameChanged` to everyone, self included); both packet layouts.

## 3. Contacts

Java `RequestExAddContactToContactList`, `RequestExDeleteContactFromContactList`, `RequestExShowContactList`, `ExShowContactList`, `ExConfirmAddingContact`, `ContactList.add`/`remove` vs `game_loop/social/contacts.rs`, `network/server_packets/friend.rs`. (Removes backlog "Not compared: contacts".)

1. **V, J: the add confirmation went out on the clan-hall auction opcode.** Java writes `ExConfirmAddingContact` as `EX_AGIT_AUCTION_CMD` (FE:0xD2). That is High Five's number for this packet, where `EX_CONFIRM_ADDING_POST_FRIEND` was 0xD2 and `EX_RECEIVE_SHOW_POST_FRIEND` 0xD3. On this protocol both moved up by one: `ExShowContactList` was moved to 0xD4, but the confirmation kept 0xD2, which the client reads as the auction command. Every Mobius chronicle after High Five has the same slip. **F** (J, fixed) FE:0xD3 `EX_CONFIRM_ADDING_POST_FRIEND`. The now-unused `EX_AGIT_AUCTION_CMD` constant was removed. Test `the_contact_confirmation_uses_the_post_friend_opcode`.
2. Compared and matching: the `AllowMail` gate on all three, the add checks in Java's order (exact name already listed, own name, 100 names, unknown name, case-insensitive duplicate), the case-insensitive name→id lookup, the remove path and its messages, `ExShowContactList`'s layout.

## 4. Petitions

Java `RequestPetition`, `RequestPetitionCancel`, `RequestPetitionFeedback`, `PetitionVotePacket` vs `game_loop/moderation/petition.rs`, `network/server_packets/chat.rs` (PetitionManager itself was round 16).

1. **M: the GMs heard of a new petition after the petitioner's receipt.** `submitPetition` broadcasts "has submitted a new petition." to the GMs before `RequestPetition` sends the three receipt messages. Only the order across recipients differed (it matters when the petitioner is a GM). **F**.
2. Compared and matching: the type bound, the gate order (visible GM, `PetitioningAllowed`, one pending petition, pending cap, the daily cap with its count, the 255-unit length), the three receipt messages and their parameters; the cancel paths (GM ends the consultation, a pending petition cancelled with the remaining count as a string and the GMs told, the two failure messages); the feedback's rate bound, the last GM name gate and the stored row; `PetitionVotePacket` (opcode 0xFC, empty).

## 5. RequestGMCommand and the GMView packets

Java `RequestGMCommand`, `GMViewCharacterInfo`, `GMHennaInfo`, `GMViewPledgeInfo`, `GMViewSkillInfo`, `GmViewQuestInfo`, `GMViewItemList`, `GMViewWarehouseWithdrawList` vs `game_loop/admin/mod.rs` `handle_request_gm_command`, `network/server_packets/{gm_view,clan}.rs`, `network/enter_world.rs`.

1. **M: the panes named the player as the GM typed it.** `World.getPlayer(name)` ignores case and every packet writes `player.getName()`; the port wrote the typed string. **F**. Test `the_gm_panes_name_the_player_as_stored`.
2. **M: a clan's warehouse pane was named after the clan.** `GMViewWarehouseWithdrawList(int, Clan)` writes `clan.getLeaderName()`. **F**. Test `the_clan_warehouse_pane_names_the_leader`.
3. **M: `GMViewPledgeInfo` wrote rank 0.** **F** `standing.rank` (`clans::clan_rank`, already computed by `pledge_standing`); also fixes `//pledge info`. Removes backlog "`GMViewPledgeInfo` writes rank 0". Test `the_pledge_pane_writes_the_clan_rank`.
4. **M: `GMViewSkillInfo` listed the skill book alone.** Java writes `Player.getSkillList()`: the book plus the transient clan and item skills, without the `blockActionUseSkill`/alchemy/hidden ones, the transform filter, each skill's sub-level and `isEnchantable`, and the disabled flag for a clan skill (`SkillTreeData.isClanSkill`) while the clan's reputation is negative. The port wrote sub-level 0 and enchantable 0, and its clan check could never be true (clan skills are not in the book). **F** the row computation behind `SkillList` is split out (`enter_world::skill_list_rows`, `helpers::skill_list_rows`) and both packets write it; `GMViewSkillInfo` writes 0 where `SkillList` has the reuse group. Test `the_skill_pane_lists_the_clan_skills_too`.
5. **M: `GmViewQuestInfo` listed completed quests and quest 1.** `getAllActiveQuests` keeps the started quests whose id is above 1; the port listed every quest state with an id above 0 (a completed one with cond 0). **F**. No test: the test world has no quest scripts registered.
6. **M: the item rows were always "available".** `GMViewItemList` and `GMViewWarehouseWithdrawList` write `ItemInfo(Item)`, whose byte is `Item.isAvailable()` on the owner: the item's conditions on the player (a pet's bag and a clan warehouse, with no player owner, answer true). **F** both take the unavailable object ids (`conditions::unavailable_items`), from `RequestGMCommand` and the `//` item commands that answer with `GMViewItemList` (`admin/items.rs`); `//show_pet_inv` passes none. Removes `GMViewItemList` from backlog "The available byte is still 1 in other ItemInfo(Item) rows". Test `the_inventory_pane_writes_the_available_byte`.
7. **M: the status pane's experience fraction was a double division.** Java computes `(float) (exp - this) / (next - this)` in float and writes it widened to a double; the port divided in `f64`, so the low bits differed. **F**. Test `the_status_pane_exp_fraction_is_a_float_division`.
8. Compared byte for byte and matching: the opcodes (0x95, 0x96, 0x97, 0x99, 0x9A, 0x9B, 0xF0), `GMViewCharacterInfo`'s field order (the repeated physical attack speed, the fly pair written twice, the literal 321 as a byte, the attack element as −2 when none, the six defences), `GMHennaInfo` (INT STR CON MEN DEX WIT LUC CHA, the premium slot's raw duration), `GMViewPledgeInfo` (the online member id as a byte), the two `GMViewItemList`/`GMViewWarehouseWithdrawList` pages, `GmViewQuestInfo`'s trailing short. The handler's gate (`isGM && allowAltG`), the clan-name case for command 6 only, the henna panel after commands 1 and 5.

## 6. RequestGmList, SendBypassBuildCmd

Java `RequestGmList` → `AdminData.sendListToPlayer`, `SendBypassBuildCmd` → `AdminCommandHandler.onCommand` vs `game_loop/admin/mod.rs`, `game_loop/client/dispatch.rs`, `network/client_packets/social.rs`.

1. **M: an empty `//` command was dropped.** Java trims the string and runs `admin_` + it; `admin_` has no handler, so a GM reads "The command '' does not exist!". The port ignored an empty command, and with the top level's auto-grant for unlisted commands `admin_` alone would have reached the dispatch. **F** an empty command goes through and has no handler at any level. Test `an_empty_build_command_does_not_exist`.
2. Compared and matching: the GM list (who asks decides whether hidden GMs are listed, " (invis)" on them, `GM_LIST` then one `GM_C1` per name, or the "no GMs currently visible" message); the build command's trim and `admin_` prefix with confirmation on.

## 7. Snoop

Java `SnoopQuit`, `Snoop`, `Player.broadcastSnoop` vs `game_loop/social/chat/mod.rs`, `network/server_packets/chat.rs`.

1. Compared and matching: `SnoopQuit` (no target, nothing changes; otherwise both sides are unlinked), the `Snoop` layout (id, name, the unknown 0, the chat type's client id, speaker, text).
2. **M: NPC lines and announcements are not mirrored to snoopers.** Java mirrors every `CreatureSay` a snooped player receives (`CreatureSay.runImpl`). Left: the port mirrors player chat at the chat path; a general mirror needs a hook on every `CreatureSay` send, a per-send check across all senders (backlog line stays).

## 8. AdminForgePacket, ExServerPrimitive

Java `AdminForgePacket.generate`, `ExServerPrimitive.writeImpl` vs `game_loop/admin/pforge.rs`, `network/server_packets/movement.rs`.

1. Compared and matching: the operand types (`c`/`d`/`h` via `Integer.decode`, `f` double, `s` string, `b`/`x` `BigInteger.toByteArray`, `q` long), `ExServerPrimitive`'s layout (name, origin, the two 65535s, points before lines, RGB as three ints, the name-coloured flag). Java never names a line, so the port's empty line name matches every caller.
2. **M: an int operand wider than 32 bits.** `Integer.decode` throws on it and the forge shows its usage; the port's `decode_i64` truncates to the operand width. Left: the GM gets the low bits of what they typed, not a refusal. This is a debug tool and the third opcode (validated up to 2³²−1 but written with `Integer.decode`) only works the port's way.

## Left

- §5.8 / §5.4: `getDisplayId`/`getDisplayLevel` (skills) and `getDisplayId` (items) are not modelled; on this dist only three custom skills (49991, 49992, 100000) carry a `displayId`, and no item does. `SkillList` has the same gap.
- §7.2: Snoop does not mirror NPC lines and announcements (backlog line kept).
- §8.2: the forge truncates an over-wide int operand where Java refuses it.
- Outside the batch, seen in passing: `AdminCommandHandler`'s confirm text is "Are you sure you want execute command '…' ?" in Java and "…want to execute…" in the port (the handler's own unit).
