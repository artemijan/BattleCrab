# Parity audit 2026-12-24, round 32 backlog: path-search/login-skill tail

Java reference: L2J_Mobius `368d1d560b0`, `L2J_Mobius_05.0_Salvation` (read with `git show`).

Java files: `ai/AbstractAI.java` (`clientStopMoving`), `model/actor/Creature.java` (`moveToLocation`, `stopMove`, `getAllSkills`), `model/actor/Player.java` (`restore`, `restoreCharData`, `refreshOverloaded`, `refreshExpertisePenalty`, `sendSkillList`, `getSkillList`), `network/clientpackets/EnterWorld.java`, `dist/game/data/stats/skills/04200-04299.xml` (4270), `dist/game/data/stats/skills/17500-17599.xml` (17569).

Port files (under `crates/gameserver/src/`): `game_loop/space/position.rs`, `game_loop/client/lobby.rs`, `game_loop/helpers/send.rs`, `game_loop/stats/weight.rs`, `game_loop/skills/expertise.rs` (comment); read: `game_loop/combat/intent.rs`, `game_loop/items/item_skills.rs`, `game_loop/stats/passive_skills.rs`, `game_loop/character/player_info.rs`, `model/player_load.rs`.

Tests: `game_loop/tests/round32_backlog_tail_tests.rs`; round 31's `a_stop_during_a_path_search_keeps_the_offset` is removed (it pinned the behaviour item 1 reverses). Built with `cargo check` / clippy; the tests were not run (the main agent runs the suite after the merge).

Legend: **F** fixed, **C** compared and matches, **Left:** not done, with the reason. V/M/J are the backlog's severities.

## Entries

1. **M** `stop_movement` does not drop a path search still out (`PathWait`), so a chase stopped mid-search starts when the reply lands; Java's search is synchronous — round31-backlog-tail §Left.
   **F.** `clientStopMoving(null)` is `if (_actor.isMoving()) _actor.stopMove(null); _clientMovingToPawnOffset = 0;`. Java's `moveToLocation` runs the geodata search inline, so by the time anything can stop the creature its move is set and `isMoving()` holds. The port's `PathWait` stands for that move. `position::stop_movement` now counts it as moving, as `handle_cannot_move_anymore` already did: it removes the `PathWait` (so the reply lands stale in `handle_path_result` and starts nothing), zeroes the offset unconditionally, and calls `stop_move_at`, which broadcasts `StopMove` (self included). This also covers the in-reach stops of the player thinks (attack, cast, interact, pick-up) and an NPC relocation (`npc::relocate_npc`'s `stopMove(null)`): a search still out could otherwise start a walk after the swing, or from the old spot. The round-31 exception that kept the offset during a search is gone with it.
   Tests `a_stop_during_a_path_search_drops_the_search`, `an_npc_stop_during_a_path_search_drops_it`.

2. **M** Item/option skills (Expertise runes, weight-limit items, agathions) are granted after the EnterWorld burst, so a penalty they move is refreshed post-spawn with packets; Java grants them before its penalty refreshes — round31-backlog-tail §Left.
   **F.** `Player.restore` (run from `CharacterSelect` → `GameClient.load`, before `setClient`) does `getInventory().restore()` (the equip listeners: `applyItemSkills`, item skills, enchant options, soul crystals, agathions, augments), `restoreCharData()` (skills with `restoreDualSkills`, the ability check, henna and its skills), then `recalculateStats(false)`, `refreshOverloaded(false)`, `refreshExpertisePenalty()`. Nothing reaches a client: `Player.sendPacket` does nothing while `_client` is null. `EnterWorld` then sends its burst off the restored player.
   The port built the burst from the load bundle and granted all of those after `spawn_into`, with the session already registered, so a grant that moved a penalty sent masked `UserInfo`, a second `SkillList`/`AcquireSkillList` and `EtcStatusUpdate` after the burst, and the burst's own values (skill list without the item grants, penalty bytes) were stale.
   Now `handle_enter_world` spawns the bundle before the burst and keeps the session out of `world.clients` until the burst is out. The new `restore_char_data` runs the restore's grants on the live player in Java's order: augment bonuses, enchant options, soul crystals, agathions, item skills and runes, dye skills (and their expiry tasks), dual-class skills, the ability check, the conditioned-passive pump (`recalculateStats(false)`), then `refresh_weight_penalty` and `refresh_expertise_penalty`. With no session registered, all of it is silent. The load-time `apply_at_load` passes stay, so the usual login (nothing granted that moves a penalty) has no stat change to diff. The burst now reads the live player (`PlayerView::of`, components): its `SkillList` is `skill_list_packet` (book, option/agathion/rune grants, penalty skills), its `UserInfo`, `ExUserInfoInvenWeight` (`weight::max_load`) and `ExStorageMaxCount` carry the item-skill stats, and its `EtcStatusUpdate` the final penalties. The skill-list resend after the grants is gone except for Trandon's certification skills (a login listener, after the burst in Java too). Instance restore, Ceremony of Chaos, the over-enchant sweep and spawn protection stay after the burst, as in `EnterWorld`. Clan skills are still applied by the clan login hook after the burst, as before.
   Test `an_expertise_rune_at_login_is_in_place_before_the_penalty`.

3. **M** The skill list shows only the grade penalties; Java's would also list 4270 (weight penalty) — not compared — round31-backlog-tail §Left.
   **F.** Compared. `refreshOverloaded` does `addSkill(4270 at the band)` (when the band is above 0 and not in diet mode) and `removeSkill(4270)` otherwise. `addSkill` puts it into `_skills`, `getSkillList()` is `getAllSkills()` (filtered only while transformed; 4270 is passive, `allowOnTransform`), so `sendSkillList` lists it (operateType `P`, so as a passive). `refreshOverloaded` itself sends no skill list, so the row shows on the next `sendSkillList`. The port keeps 4270 as a pump outside the book; `helpers::skill_list_rows` now adds it at the `WeightPenalty` level beside 6209/6213, which covers the login burst (item 2) and every in-game list (`GMViewSkillInfo` reads the same rows). Diet mode stores band 0, so it lists nothing, as Java's `removeSkill` does.
   Tests `a_weight_band_at_login_is_listed_as_4270`, `the_in_game_skill_list_follows_the_weight_band`.

## Behaviour changes other tests may see

- `position::stop_movement` on a creature with a `PathWait` (and no `Movement`) removes it, zeroes the offset and broadcasts `StopMove`.
- Login: the item/option/agathion/rune/dye/dual/ability grants no longer send anything after the burst (no masked `UserInfo`, no second `SkillList`/`AcquireSkillList` for them); the burst's `SkillList` includes them, and its `UserInfo`/weight/storage packets carry their stats. A login with a certification grant still sends a second list.
- The over-enchant sweep now runs after the item skills are granted (Java's order); a swept item's skills come off through the unequip path.
- `SkillList` rows include 4270 while a weight band is on.

## Left

- New: `commerce::offline_trade`'s restore still builds the player from the bundle with `apply_at_load` and does not run `restore_char_data`; so an offline trader gets no item, option or agathion skills at all (it never did). Not in this slice.
- New: `combat::target`'s talk-to-NPC stop (`stop_movement` only when `Movement` is present) does not count a `PathWait` as moving; Java's `isMoving()` would. Not in this slice.
