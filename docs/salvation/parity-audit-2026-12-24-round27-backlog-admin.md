# Parity audit 2026-12-24: round 27 backlog, admin

Java reference: L2J_Mobius `368d1d560b0`, `L2J_Mobius_05.0_Salvation`
(`ai/AbstractAI.java`, `ai/CreatureAI.java`, `ai/PlayerAI.java`,
`model/actor/Creature.java`, `model/actor/Player.java`,
`dist/game/data/scripts/handlers/chat/commands/admin/AdminEditChar.java`,
`dist/game/data/scripts/handlers/chat/commands/admin/AdminQuest.java`).

Port files: `crates/gameserver/src/game_loop/admin/editchar.rs`,
`crates/gameserver/src/game_loop/admin/gm_util.rs`,
`crates/gameserver/src/game_loop/quests/mod.rs`.
Tests: `crates/gameserver/src/game_loop/tests/round27_backlog_admin_tests.rs`.

Legend: **F** fixed, **C** compared and matches, **Left:** not done, with the reason.

1. **M `charinfo.htm`'s AI intention: Java's pre-first-move `IDLE` not tracked (the port reads `ACTIVE`).**
   **F**: the premise was wrong. A player's intention is never `ACTIVE` in Java. `AbstractAI._intention` starts at `IDLE`. The only write of `ACTIVE` is `CreatureAI.onIntentionActive`'s `changeIntention(ACTIVE)`, and `PlayerAI` overrides that method with `setIntention(IDLE)`. So every `setIntention(ACTIVE)` reaching a player lands on `IDLE`: `onActionArrived` / `onActionArrivedBlocked` ending a move, `Creature.teleToLocation`, a lost target (`onActionForgetObject`), the duel end. `clientNotifyDead` and `onActionFakeDeath` write `IDLE` directly. A player's AI is never swapped (`Player.initAI` is always a `PlayerAI`; `setAI` is used only on boats, airships and the Distrust monster). So no first-move flag is needed. `player_intention_name` now falls back to `IDLE` where it read `ACTIVE`. The derived cells (`ATTACK` / `CAST` / `INTERACT` / `PICK_UP` / `FOLLOW` from the queued intent, `FOLLOW`, `MOVE_TO`, `REST`) are unchanged. Test `charinfo_shows_an_idle_player_as_idle`.

2. **M `//quest_info` lists listener types in a fixed order (no ordered listener registry).**
   **C** the rest: Java walks `quest.getListeners()` in registration order, keeps the first time each `EventType` appears (`TreeSet.add` is used only to dedup; the printed order is the walk order), and shares the `counter` cut with the NPC and item lists. The port matches that apart from the order.
   **Left:** the order. A script's listener order is the order its Java constructor ran its `add*` / `@Register*` calls in. The port's `QuestScript` trait answers each hook with its own id slice and keeps no registration order. Recording the order would mean an ordered list of hook types in each of the 751 `impl QuestScript` blocks, each copied by hand from its Java constructor. That is neither cheap nor local. The fixed order (`ON_NPC_QUEST_START`, `ON_NPC_TALK`, `ON_NPC_FIRST_TALK`, `ON_ATTACKABLE_KILL`, …) already follows the usual quest constructor (`addStartNpc`, `addTalkId`, `addFirstTalkId`, `addKillId`), so the two differ only for scripts whose constructor departs from it. The effect is cosmetic, on a GM page.

## Left

- `//quest_info`'s listener order (no ordered listener registry; it would need an ordered hook-type list in each of the 751 scripts).
