# Parity audit, round 25 backlog: quests

Java = L2J_Mobius `368d1d560b0`, `L2J_Mobius_05.0_Salvation`: `dist/game/data/scripts/events/SavingSanta/SavingSanta.java`, `quests/Q00454_CompletelyLost/Q00454_CompletelyLost.java`, `model/itemcontainer/ItemContainer.java` (`transferItem`, `addItem`), `model/itemcontainer/PlayerInventory.java` (`addItem`), `managers/ItemManager.java` (`createItem`), `model/actor/Creature.java` (`onHitTarget`), `model/actor/Npc.java` (`canBeAttacked`), `config/NpcConfig.java` (`AltAttackableNpcs`), and the quest scripts named below.
Port = `crates/gameserver/src/`: `scripts/events/saving_santa.rs`, `scripts/quests/q00454_completely_lost.rs`, `game_loop/character/inventory.rs` (`give_transferred_item`), and the quest files named below.
Slice: 5 lines of `docs/salvation/backlog.md` (Quests).
Legend: **F** fixed, **C** compared and matches (or the port already does what Java means), "Left:" with the reason. V/M/J as in the backlog.
Tests: `game_loop/tests/round25_backlog_quests_tests.rs` (not run here; the main agent runs the suite).

## Entries

1. **M** Saving Santa: the `onAggroRangeEnter` line (`NPC_STRINGS[8]`) is missing; the random line is `AH_OKAY` + roll(3) where Java's is `NPC_STRINGS[10 + rnd(4)]`.
   - The aggro line: Java's constructor registers no aggro-range id for the turkey, and Thomas D. Turkey (13183) is a `Folk` with no aggro range (the script's own "FIXME: Increase Thomas D. Turkey aggro rage"). Java never says it. That is datapack as written, so the port says nothing either. **C**, with a note in the file header.
   - The random line: Java's array lacks 1800730 ("Have you done nothing but rock-paper-scissors??"), so from index 12 on every index is one id further than its comment says. F262 already fixed the other lines. `NPC_STRINGS[10 + rnd(4)]` gives 1800728, 1800729, 1800731 and 1800732. The comment names the four lines 1800727..=1800730. The port's `AH_OKAY + roll(3)` dropped the fourth. **F** (J, fixed): `AH_OKAY + roll(4)`. Test `the_turkeys_lost_round_lines_are_the_four`.
2. **M** Stale accept buttons also left in the `hasItem`-gated Lionel quests and 142/143.
   - Lionel quests 10812, 10874, 10876, 10877, 10880, 10881, 10883. Java's case is `if (hasItem(list)) { startQuest(); htmltext = event; }`, whatever the state. The arm now starts only from CREATED (offer conditions still checked). Otherwise it shows the page while the hunter's list is held and answers nothing without it. **F**. J, fixed: a re-press does not start the quest again. For 10883 it also does not reset the two boss kills (`qs.set(CAMILLE/KAIN, "false")`). The 10881 port keeps its page names `34236-*` (Java's case has the typo `34326-*`; the files and the NPC are 34236). Test `a_stale_lionel_accept_wants_the_hunters_list`.
   - 142/143: Java's `30894-02.html` case only returns the page. The start is in `30894-01.html`, while the port starts at `30894-02.html` from CREATED. A re-press now shows the page without starting anything. **F**.
3. **M** A split trade stack is a new instance in Java (`ON_ITEM_CREATE`); the port passes it as an add only.
   - Java `transferItem`, when the receiver already holds a stack of a stackable item: `targetitem.changeCount` only, with no `addItem` and so no event. Otherwise a stackable item arrives through `target.addItem(process, itemId, count, …)`, which is `ItemManager.createItem`, giving `ON_ITEM_CREATE` and then `ON_PLAYER_ITEM_ADD`. A non-stackable item moves whole (`addItem(Item)`, `ON_PLAYER_ITEM_ADD` only).
   - **F**: `give_transferred_item` checks for the receiver's stack before inserting. It queues the event only when there was none, with `created` = stackable. The round-24 J fix (the receiver's listener, not the giver's) stands. The add listener no longer runs on a merge into an existing stack, as in Java. Test `a_traded_stack_is_a_new_instance_unless_it_merges`.
4. **M** A re-clicked stale accept button answers nothing where Java returns the page: the shared multi-quest files and the if-chain Java.
   - Each port arm was read against each quest's Java case by hand. The rule is round 24's: start (and any gift, variable or memo reset) only from CREATED, and a CREATED player who fails the offer is still refused. Pages, talk, screen messages, tutorial ids and the instance entry replay as Java replays them.
   - Plain (`startQuest` + page), now **F**:
     - Shared files: adventurer_daily_hunt (485, 488, 489), chain_key_quest (10762, 10763), crystal_caverns_daily (471–473), dimensional_warp (10801–10807), dragon_valley_hunt (10531, 10532, 10799, 10800), ertheia_assassination (10523, 10524, 10527, 10528), mysterious_suggestion (10748, 10749), fairy_settlement_dailies (585, 586, 774; 773 was already done), garden_of_genesis_dailies (468, 469), swampland_dailies (581–584), under_foot (511, 512), within_the_darkness (726, 727), best_choice_missions (10575–10579), faction_hunt_daily (842, 932: the mission page), pet_ticket_quest (42–44).
     - Quests: 146, 240, 452, 754, 10552, 10553, 10555, 10556, 10557, 10559, 10735, 10845, 10854.
   - With more in the case, **F**:
     - Gifts stay in the CREATED branch (J, fixed: Java gives them again): dragon_jewel (10504/10505 crystal), hierarch_altar_round (16/17 altar items), 19 (veal), 451 (beads), 10274 (scrolls), 10290/10291 (necklace), 10554 (supply list; its screen message replays).
     - Variable and memo resets stay there too (J, fixed): third_class_transfer_quest (10341–10346 `STARTED_CLASS`), 469 (the lookout count, which the port does not reset anyway), 754 (the three kill counts, likewise), 386 (memo 336). For 386 the two sounds and the tutorial mark replay.
     - endrigos_hunts (10379/10380): Endrigo's line replays.
     - 10552: the tutorial id and the nest entry replay.
     - 10553 and 10555: the screen message replays.
     - 270: `32757-02.htm`/`-04.html` check only the level and 10288 whatever the state; the port no longer refuses a started player, and starts only from CREATED.
     - kekropus_boss_quest (10858/10859): Java's `05.htm` case sets no page at all (null on every press). The port shows the page, as for 10799 (F204), and now on a re-press too. J, fixed, with a comment.
   - Compared and left as they are (Java's case is `if (qs.isCreated())`, so a re-press answers null and the port's `None` matches): nikola_contract (184/185), 421. **C**.
   - The 10881 and Lionel `hasItem` arms are entry 2.
   - Test `a_stale_accept_in_a_shared_file_shows_its_page` (485), `a_stale_accept_with_a_gift_shows_the_page_only` (451).
5. **M** Q454: the soldier's `onAttacked` half needs the Folk soldier to be struck, which nothing allows.
   - That is no longer true. `AltAttackableNpcs` (True on this dist, `Npc.canBeAttacked`) lets a player force-attack a Folk, and the port wires it (`combat::target::npc_can_be_attacked`). The blow reaches `npc_receive_damage`, and `FolkStatus` keeps the HP.
   - Java's `ON_CREATURE_ATTACKED` fires from `onHitTarget`, so on auto-attack hits only.
   - **F**: the soldier now declares `damage_received_npcs`. Its listener, on a hit without a skill, sets script value 1, drops the follow and stops (`setIntention(IDLE)` then `ACTIVE`), and arms `SAY_TIMER1`, which says GASP (1620046) to those who know him. Its `TerminateReturn` is dropped by `notifyEvent`, so the blow lands.
   - To make this hold, the soldier's script value now follows Java: 0 rushing, 1 struck, 2 on the way (set at departure), 3 at Ermian's side. Before, the port used 1 for "arrived", which a blow would have collided with. As in Java, arrival needs value 2, so a soldier struck on the way no longer arrives.
   - Test `q454_a_struck_soldier_gasps`.

## Left

- New, found on the way:
  - **M** A soldier of Q454 struck while on the way never arrives in Java either: value 1 fails `onMoveFinished`'s `isScriptValue(2)` and the follow is dropped, so the escort runs out of time. The port does the same. Whether a blow mid-escort is meant to end it is not clear from the script. Kept as Java (user decision if it should be J-fixed).
  - **M** Q454 `onCreatureSee` in the port runs at script value 0 only, as Java. Before this round the port's value stayed 0 during the escort, so the soldier was set running on every player seen. With Java's values that no longer happens (a side effect of entry 5, not a separate fix).
