# Parity audit 2026-12-24, round 24 backlog: Network/packets (second half)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation` (read with `git show`). Port = `crates/gameserver/src`.

Files touched (by entry):
- §2 and §9, the item rows: `network/{enter_world,trade}.rs`, `network/server_packets/{attribute,commission,gm_view,mail,npc,private_store,warehouse}.rs`, `game_loop/items/{conditions,appearance,attributes}.rs`, `game_loop/commerce/{shop,warehouse,commission,private_store}.rs`, `game_loop/admin/{items,mod,world_cmds,editchar}.rs`, `game_loop/community_board/merchant.rs`, `game_loop/character/inventory.rs`, `game_loop/social/chat/mod.rs`, `game_loop/client/lobby.rs`, `game_loop/mail/mod.rs` and `game_loop/servitor/feeding.rs`.
- §4, NpcSay: `game_loop/npc/say.rs`, `game_loop/quests/ctx_npc.rs`, `game_loop/npc/bosses/core_boss.rs` and the scripts named there.
- §5, the skill name: `commons/src/system_messages/mod.rs`, `network/server_packets/system_message.rs`, `model/skill/mod.rs`, `data/skill_data/{mod,parse,build/mod}.rs`, `game_loop/skills/effects/ticks.rs` and the 24 `SkillName` sites.
- §6, NPC StatusUpdate: `game_loop/stats/regen.rs`, `game_loop/combat/damage.rs`, `game_loop/npc/mod.rs`, `game_loop/skills/instant.rs` and `model/components/stats.rs`.
- §7, the reuse delay: `network/server_packets/effect.rs` and its callers.
- §10, the invite slots: `model/components/social.rs`, `game_loop/party/{invite,membership,mod}.rs`, `game_loop/clans/{mod,membership,alliance}.rs` and `game_loop/character/requests.rs`.

Legend: V = visible in ordinary play, M = minor or edge case, J = Java's own bug. Outcome: **F** fixed, **C** compared and matches, or "Left:" with the reason. Tests are in `game_loop/tests/round24_backlog_net_b_tests.rs`. They were type-checked and linted, but not run.

## Entries

1. **M** The per-player html action registry (`addHtmlAction`/`validateHtmlAction`/`clearHtmlActions`). Left: Java records every action of every html page it sends (`AbstractHtmlPacket.buildHtmlActionCache`), and it checks each bypass against that record and the origin NPC. The port has no single place where html is sent. Every NPC, quest, board and admin page would have to register its actions, and every test that sends a bypass with no page first would need rewriting. The change cuts across the whole engine.
2. **M** The race filter in `Item.getVisualId()`. `AbstractItemPacket.writeItem` writes `item.getVisualId()`, which is 0 when the appearance stone's races leave out the owner's race (`Item.asPlayer()`, the owner).
   - **F** for the owner's own rows. `network::enter_world::OwnerRows` holds what the owner answers for a row: the "available" byte and the visual id. `conditions::owner_rows` fills both for a player. `conditions::pet_owner_rows` does the same for pet items: their owner is the pet's master (`PetInventory.getOwnerId`), and Java treats them as always available.
   - `write_item_row` takes it, and so do ItemList, InventoryUpdate, the quest item list, the GM views, warehouses, shops, attributes, ExRpItemLink and the pet list. A clan warehouse has the clan as owner, so no player and no filter, as in Java.
   - On EnterWorld the re-sent rows now cover the unavailable rows and the hidden visuals together.
   - Left: rows of another player's item (trade, private store, mail attachment, commission listing). Java copies the seller's filtered visual id into the `TradeItem` when it is built; the port still writes the stored id there. The backlog line now names only that.
   - Test `owner_rows_answer_the_visual_id_and_the_available_byte`.
3. **M** The GM bypass-exception page. **C**: there is no matching path. Java builds this page from an exception thrown inside the bypass routing. The port's handlers return instead of throwing. A Rust panic is caught for each packet in `net/session.rs`, and by engine design it disconnects that client, because its state may be half-written. That is not a bypass-routing outcome a page could report.
4. **M** The 77 `broadcastPacket(new NpcSay…)` sites against `broadcastSay`.
   - **F**: `broadcastPacket` reaches every known player; `broadcastSay` reaches only those within 1250. New `npc::say::npc_say_known` and `npc_say_known_param`, and `QuestCtx::npc_say_known_of`, broadcast to all known players.
   - Every Java `broadcastPacket(new NpcSay…)` site was compared with its port line and switched: Core (6 lines), the Chamber of Prophecies, the Mystic Tavern's `msg_` handler, Q10455 (both lines), the area monsters' HEY_THAT_HURT, leopard and CALL lines (MASA stays `broadcastSay`), Q00491, the Lailly line in Talking Island folk, Endrigos hunts, Q10374 to Q10378, Q00454's SAY_TIMER2, Fantasy Isle's WE_LOVE_YOU_ALL, AT_THE_ALTAR in the area scenes, the Atelia manager, the dimensional wrap, the Altar of Shilen, the wild-area cemetery lines and Saving Santa.
   - Sin Eater and the tavern employees already did this.
   - Q10455 had `NPC_GENERAL: i32 = 0` (ChatType ALL), and so did `combat_npcs.rs` (Crimson Hatu Otis and the Prison Guards, all `broadcastSay(NPC_GENERAL)`). Both are removed: the lines now go out as NPC_GENERAL (22).
   - Test `npc_say_known_reaches_past_1250`.
5. **M** `SmParam::SkillName` had no sub-level and no display-id text branch. **F**:
   - The variant is now `{ id, level, sub_level }`, and both SystemMessage writers write the sub-level.
   - `Skill.display_id` is parsed from `displayId`.
   - `Skill::name_param()` is `SystemMessage.addSkillName(Skill)`: the name as text when the display id differs from the id, otherwise (id, level, subLevel).
   - Each of the 24 sites follows its Java overload:
     - `addSkillName(skill)` calls `name_param()`: the buff finished/in-use messages, reuse, cast start, the air-ship refusal, support, continuous effects, etc items, item skills, pet items, instant effects and the baby pets.
     - `addSkillName(id)` sends (id, 1, 0): the condition refusal (it used the skill's level), TakeCastleStart (it used the level), a new clan skill (it used the level), night stats, the seasonal events, `//` GM tests and the enchant success.
     - The blessed-enchant failure names the known skill, its sub-level kept. Acquire sends sub-level 0.
   - Test `skill_name_param_carries_the_sub_level_or_the_name`.
6. **M** NPC StatusUpdate: only the regen tick kept the MAX_MP/CUR_MP cache. **F**:
   - `stats::regen::npc_status_updates` is `Creature.broadcastStatusUpdate` for an NPC: MAX_HP and CUR_HP always, then MAX_MP and CUR_MP only when they differ from `MpStatusSent`, which it updates.
   - The cache starts at full MP when it is absent: the spawn's `initStatusUpdateCache` plus `fullRestore`.
   - It now feeds the regen tick, the HP broadcast after damage, the death broadcast and the instant-effect HP bar. Players keep their own path.
   - Test `npc_status_update_sends_mp_only_when_changed`.
7. **M** `magic_skill_use_raw` wrote reuse delay 0. **F**: `magic_skill_use_raw` and `magic_skill_use_with_action` now take the reuse delay (and the group, for the action form) and write them. Each caller passes its Java value:
   - Most pass 0, as their Java call sites do.
   - The NPC cast passes the delay it set and the skill's reuse group (`SkillCaster`).
   - The pet evolve passes 600000 (`PetManager`).
   - `//skill_test` passes the skill's delay.
   - The enchant fireworks and the TvT firework (it hard-coded 500 as the hit time) read the hit time and delay from the skill.
   - The SSQ guard and Saving Santa casts pass 1.
   - The board's magic use is the 6-arg Java form, so group -1.
   - Test `magic_skill_use_writes_the_reuse_delay_and_group`.
8. **M** The `TeleportToLocation` heading. **C**: round 23's net-a (b28dd073b) made `teleport_player` send 0, which is what Java sends for a headingless `teleToLocation(x, y, z)`. Left: headed teleports (a Java `Location` with a heading, which sets the creature's heading and sends it) are not ported. The backlog line now names only that.
9. **M** Not compared: the "available" byte in the other `AbstractItemPacket`s built from `Item`. **F**:
   - `ExReplyPostItemList`, `PackageSendableList`, `PrivateStoreManageListBuy` (its inventory rows) and `ExResponseCommissionItemList` now write `isAvailable()` through `OwnerRows`.
   - The private and freight `WareHouseWithdrawalList` do too.
   - The pet `PetItemList` and pet InventoryUpdate are always available, as at Java's PET location.
   - **C** for `PrivateStoreManageListSell`: every row there is a `TradeItem`, and `ItemInfo(TradeItem)` is always available.
   - Covered by the `owner_rows_…` test (the mail list's bytes change with the answer).
10. **M** Party, clan and alliance invites shared one request slot. **F**: Java keeps `RequestPartner` (clan and alliance) apart from the `PartyRequest`. The clan and alliance invites now live in a new `PendingPartnerRequest` component, so a pending party invite no longer makes a clan invite answer "on another task", and the reverse holds too.
    - `install_request` picks the slot from the kind.
    - `clear_linked_partner_request` and `partner_request` serve the clan and alliance answers and `refuse_if_busy`.
    - The seq-guarded timeout finds whichever slot holds the seq.
    - Logout clears both slots.
    - Sayune's `hasRequests` still reads the party slot only (Java's `_requests` map), which is right.
    - Test `party_and_clan_invites_use_separate_slots`. `clans_tests::membership` and `round15_party_window_rooms_tests` read the new slot.
11. **M** `ExStorageMaxCount`'s 300 ms debounce. Left: the F131 decision (one update per change).

## Left

- §1, the html action registry: cuts across the whole engine (reason above).
- §2: the visual-id filter on other players' item rows (trade, private store, mail attachment, commission listing).
- §8: headed teleports.
- §11: the ExStorageMaxCount debounce (F131).
- New, not in the backlog:
  - Q00454's `onAttacked` handler is not ported: the SAY_TIMER1 gasp line and the `TerminateReturn`.
  - Saving Santa:
    - The `onAggroRangeEnter` line (`NPC_STRINGS[8]`) is missing.
    - The port's random line is `AH_OKAY` + roll(3), where Java's is `NPC_STRINGS[10 + rnd(4)]`.
  - An NPC spending MP (`helpers::spend_mp`) broadcasts no StatusUpdate. Java's `reduceCurrentMp` goes through `broadcastStatusUpdate`.
