# Parity audit 22: quests batch 9, the Exalted road and the Atelia/Kamael story

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation` (quest paths below are under `dist/game/data/scripts/quests/`; the engine's `model/script/Quest.java` was read for `addKillId`'s tail and `sendNpcLogList`).
Port = `crates/gameserver/src/` (paths below are relative to it).
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** fixed in this round; "Left:" with the reason; "kept" for a J already handled the way Java means.

Covered (batch 9 of `coverage/quests.md`, 31 quests): the Exalted road 10811–10815, 10817–10819, 10825–10827, 10873, 10875, 10876, 10882, 10883; Atelia Fortress 10836, 10845, 10853, 10854; the Kamael and the giants 10537–10540, 10568, 10569; the Mother Tree 10597–10599; Parnassus 180, 181.
Each Java script was read whole against its port: talk and event pages and their gates, cond steps, kill counting (party rules, range, `getRandomPartyMemberState`), rewards (items, exp/sp, adena), level/faction/quest gates, and the quest's html folder for the buttons.

Most of these went through F237 already (buttons that paid or moved the quest at any step, kill credit, unset steps, 10825's start NPC, 10875's spellbook, 10882's missing page item, 10883's certificate, the faction levels above 6 in 10568/10569/10598/10599, 10853's and 10854's kill counts). Those fixes were re-read and hold; what is below is what was left.

Tests: `game_loop/tests/round22_quests_b9_exalted_atelia_tests.rs`.

## 1. 10812 Facing Sadness

1. **M: Elikia's cond-2 page without the proofs.** Java `Q10812` onTalk shows 31620-07 at cond 2 only while the player holds all 8,000 Proofs of Disposal, the no-quest page otherwise. Port `scripts/quests/q10812_facing_sadness.rs` showed 07 at cond 2 whatever the count. **F**: the page waits for the count. Test: `q10812_elikia_waits_for_every_proof`.
2. **M, Left: one sound at the last proof.** Java plays the item sound for every proof and the step sound on top at the 8,000th (`setCond(2, true)`); the port plays the step sound alone there. The same holds for 10813, 10819, 10882, 10598 and others: the two overlap in the client, and the port's quest scripts play one sound per event throughout. Left.

## 2. 10814 Befitting of the Status

1. **M: a step sound at each accessory.** Java moves the step with `qs.setCond(qs.getCond() + 1)`, which makes no sound; the port called `set_cond(…, true)`, which plays the step sound. **F**: no sound. Test: `q10814_an_accessory_handed_in_makes_no_step_sound`.
2. **J, kept:** Java stores the accessories in memo slots 1–4 (`i < 5`) and reads five, so the fifth accessory is never written and comes back on the list; the port keeps five slots (F237).

## 3. 10815 Step Up

1. **J, kept:** Java's `ON_PLAYER_CHAT` listener runs before the world-chat handler, so a line refused for the daily quota, the level or a ban still counts once per interval. The port counts only lines that go out (`social/chat/mod.rs` calls `notify_world_chat` after the send), which also carry the handler's own reuse window. It also sends the chat counter after each line, which Java never refreshes.

## 4. 10818 Confronting a Giant Monster, 10819 For Honor, 10813 For Glory

1. **J, kept (10818):** Java's talk at STARTED reads `qs.get("29196").equals("true")` before any boss kill wrote it, a `NullPointerException` that leaves Daichir silent; the port reads the counts as numbers.
2. **10819 / 10813 vs the Olympiad:** compared past the `verdict.rs` call sites (the backlog line for 10819). Java raises `ON_OLYMPIAD_MATCH_RESULT` with a null winner for a tie, and both listeners call `event.getWinner().getPlayer()` first, so nobody gets a proof on a tie; the port gives none for a tie. Winner and loser each get a proof; every Ceremony of Chaos member gets one. Matches. 10819 is struck from the backlog line.

## 5. 10827 Step Up to Lead

1. **J, kept (F237):** Java's last button calls `player.setNobleLevel(2)` ("Give Exalted status here?"), so this sub-test alone made the player Exalted; the port grants the rank in 10823, Lionel's own test.

## 6. 10853 To Weaken the Giants

1. **M: the kill list went out twice.** Java sends the Mimillions' and the deltas' list from `onKill` and has no `getNpcLogList`, so `addKillId`'s tail sends nothing: one list a kill. The port's `on_kill` sent the list, and the kill dispatch's tail (`game_loop/quests/dispatch.rs`) sent it again while the step lasted. **F**: the script sends its own only on the step's last kill (after which the list is empty and the tail sends nothing), so that kill still shows the full count. Test: `q10853_the_list_goes_out_once_a_kill`.
2. Kept: the port lists Mimir at cond 3 (Java shows no counter there).

## 7. 10883 Immortal Honor

1. **M: the killer's list went out twice.** Java's `actionForEachPlayer` sends each member's list once (Java's list is empty, F237 gave the port a real one). The port sent each member's from `on_kill`, and the dispatch tail sent the killer's again. **F**: the killer's own send is left to the tail, except on the step's last kill. Test: `q10883_the_killer_gets_one_list_a_kill`.

## 8. 10568 Kamael's Technological Advancement, 10569 Declaration of War

1. **J, fixed: the member who took the kill saw no count.** Both pick a party member with `getRandomPartyMemberState`; 10568 then sends `sendNpcLogList(killer)` and 10569 relies on `addKillId`'s tail, which also goes to the killer. When another member takes the kill, the killer's tracker does not move and the taker's is never refreshed. **F**: the taker gets their own list when they are not the killer (the tail still covers the killer). Test: `q10568_the_member_who_takes_the_kill_gets_the_list`.
2. **J, Left (10569): the finished quest reopens.** Java's COMPLETED branch is a daily's template: `isNowAvailable()` is false (no restart time is ever set, `exitQuest(false, true)`), so it falls through to `qs.setState(State.CREATED)` behind a no-quest page, and the next talk offers the quest again with its 444 billion exp. The port keeps the quest once, as every other step of the story and the quest's own pages read.
3. Kept (F237): 10569 resets the kill count between the soldiers and the hunters; Ramona's kill alone moves cond 4 (Java took any kill).

## 9. 181 Devil's Strike Back, Advent of Balok

1. **M: no item sound for the contract and the reward.** Java plays `ITEMSOUND_QUEST_ITEMGET` when Balok's contract is given and when the reward is paid; the port played neither. **F**; 181's kill now runs 180's (`proof_for_the_party` in `scripts/q00180_…`), the two being the same but for the item. Test: `q181_contract_and_reward_play_the_item_sound`.

## 10. The rest, read and matching

- **10811, 10817, 10873** (Lionel): gates (noble, 10811/10823 completed), the mission lists, the certificate and level checks, rewards. 10811's cond 3 is looked at on each sub-test's `SUBQUEST_FINISHED_NOTIFY` and on ability-point changes, as Java.
- **10825, 10826**: marks of valor from a finished siege for whoever stands in its zone; the Lady Knife enchant pages (0, 1–4, 5–6, 7, 8+) and the fourteen weapons. Match.
- **10875, 10876**: as F237 left them (the faction's trust stands in for the two certificates nobody writes; fifty stews and eighty gemstones taken, not all).
- **10836, 10845, 10854**: Elikia's seal and the reports' step (driven from 10837–10840); the captives' rescue, its log and Hurak's pay; the four strongholds' reports, Geork and Hummel, Burnstein and Van Dyke's pay. 10854 sends its list twice a kill at cond 2, from `onKill` and from the tail, in Java as in the port.
- **10537–10540**: Retbach's shine stone, the thirty raised giants, the report and his last scene; 10538's hundred Demon's Traces at a sure chance (`giveItemRandomly` without the NPC); 10539's three keepers with the party (height not counted); Mimir for 10540. Match.
- **10597–10599**: the 200 giants and the ten of each likeness with the party, 2,000 tokens of Lithra's regard, the thirty and Lithra's thread. Match.
- **180**: Baylor's mark for each member near the kill at cond 1, paid at the next talk. Match.

## Left

- **M** 10812 (and the other proof hunts of the batch): Java plays the item sound and the step sound together at the last proof; the port plays the step sound alone, as its quest scripts do throughout — §1.2.
- **J** 10569: Java's COMPLETED branch reopens the quest at the next talk; the port keeps it once — §8.2.
- 10876's stew, 10882's storybooks and 10883's two bosses have no source in the datapack (Java's own TODOs; F237), so those three cannot be finished yet.
