# Parity audit 6: quests 10000 and up, top levels

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation` (quest paths below are under `dist/game/data/scripts/quests/`).
Port = `crates/gameserver/src/` (paths below are relative to it).
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Status (2026-12-23): every V and M finding fixed (**F**); the J findings were already handled the way Java means, as noted.

Covered: the thirty quests from 10000 up that no F-entry, no checked line and no earlier round named, highest start level first (another round takes them from the lowest):
10879 (105); 10880, 10881 (104); 10874, 10877 (103); 10832, 10833, 10849, 10851, 10852, 10856, 10857, 10858, 10859 (102); 10837, 10838, 10839, 10840, 10841, 10844, 10846 (101); 10823, 10824, 10829, 10830, 10831, 10843 (100); 10820, 10821, 10848 (99, the highest ids of that level).
The shared code they run on was read with them: `scripts/kekropus_boss_quest.rs` (10858, 10859), `QuestCtx::retarget_random_party_member`, `players_for_each`, `in_range_of_npc`, `give_item_randomly(_without_npc)`, `send_npc_log_list` and the kill dispatch's log-list tail (`game_loop/quests/dispatch.rs:505`).

Gaps: none. Every one of the thirty is ported.

Most of these went through F237 already (the buttons that paid or moved the quest at any step, kill credit for anyone holding the quest, 10856's and 10857's finished quests wiped at the next visit, 10881's and 10877's pages); what is below is what was left.

## 10874 Against the New Enemy

1. **M: a kill out of reach in height gave no proof.** Java `Q10874` 263 checks the member with `LocationUtil.checkIfInRange(ALT_PARTY_RANGE, npc, player, false)`: the height is not counted. Port `scripts/quests/q10874_against_the_new_enemy.rs:125` passed `include_z = true`, so a party member on a ledge or slope within range on the map but over `AltPartyRange` in 3D got nothing. **F**: the check leaves the height out.
2. **M: the step moved on below level 103, and a proof past ten thousand could fall.** Java 265-273 gives a proof only while there are fewer than ten thousand (the 90% roll is not made otherwise) and sets cond 2 only when every proof is there *and* the level is 103 or more: who lost a level with the last proofs stays at cond 1 and moves on at the first kill after levelling up again, without a proof more. Port :118 rolled at every kill, gave a proof whenever the roll hit and set cond 2 at ten thousand whatever the level. Sporcha's page at cond 1 (Java 214-224) is 34230-07 ("You have 10,000…") when every proof is there, 34230-06 otherwise; the port showed 06 at cond 1 always (07 at cond 2 and 3 stays: Java shows nothing there, and 07 is the page meant for it). **F**: Java's order and gate; Sporcha's cond-1 page goes by the count.

Test for both: `quests_tests::round6_d::q10874_proofs_ignore_height_and_the_step_waits_for_level_103`.

## 10857 Secret Teleport

1. **M: a champion's kill paid the champion bonus.** Java `Q10857` 197 calls the `giveItemRandomly(player, itemId, amount, limit, chance, playSound)` overload, which passes no NPC, so a champion drops at the plain chance and amount. Port `scripts/quests/q10857_secret_teleport.rs:109` called `give_item_randomly`, which reads the killed NPC for the champion bonus: up to `ChampionRewardsAmount` pieces a kill. **F**: `give_item_randomly_without_npc`. Test: `quests_tests::round6_d::q10857_map_pieces_take_no_champion_bonus`.
2. **J: the piece went to the killer.** Java 196-197 picks a party member with `getRandomPartyMemberState(killer, -1, 3, npc)`, checks that the pick is at cond 2, then gives the piece to `killer` — who may not hold the quest at all. The port picks among the members at cond 2 and gives to the pick, as meant. Left.

## 10838 The Reason for Not Being Able to Get Out, 10839 Blackbird's Name Value, 10840 Time to Recover (and 10852's kill)

1. **M: the kill list showed "0" before the first kill.** Java `Q10838` 181, `Q10839` 173 and `Q10840` 174 return the "Defeat the Embryo" entry only once the count is above 0 (`killCount > 0`), else the empty list; `startQuest` sends that list, so Java's tracker shows nothing until the first kill. Port `q10838_…:117`, `q10839_…:108`, `q10840_…:109` listed the entry with 0. **F**: nothing is listed at 0.
2. **M: each kill sent the kill list twice.** Java sends it once, from `addKillId`'s tail (`Quest.java` 1605-1615: `onKill`, then `sendNpcLogList` when the list is not empty); these three scripts and 10852's (`Q10852` has no send of its own either) do not send it in `onKill`. The port's kill dispatch has that tail (`game_loop/quests/dispatch.rs:527`), and the four `on_kill`s sent it a second time; on 10852's last kill the script's copy went out though Java sends none (the step is over, the list is empty). **F**: the scripts' own sends are gone. (10837 keeps both: Java's `onKill` there builds and sends its own `ExQuestNpcLogList` before the tail.)

Test for both: `quests_tests::round6_d::hunt_lists_start_at_the_first_kill_and_go_out_once`.

## 10856 Superion Appears

1. **J: "Move to Superion" moved the quest to its last step from anywhere.** Java `Q10856` 90-95 sets cond 3 and teleports at any state, so a player at cond 1 skips Meldina. The link is on 34222-04 and 34222-08, both pages of cond 3; the port (F237) answers the button at cond 3 only. Left.

## 10880 The Last One Standing, 10881 For the Pride

1. **J (noted, not changed): the second NPC's page for a quest not taken.** Java's CREATED branch answers `noItem.html` at Ferin (10880) and Logart Van Dyke (10881) as well as at the start NPC. The port lists a CREATED quest only at its start NPC (`dispatch.rs:172`), so the page is never asked for there. It is the quest-list rule of the whole engine, not of these two; left.

## Compared and found matching

- **10879** Lionel's fifth test: start gate (105, 10873 finished), the list given at the start, the reward only with all four certificates and level 104.
- **10880**: the four lands' 53 monsters, party within `AltPartyRange` in 3D (`isInsideRadius3D`), proofs only at cond 1 (F237), the three faction buttons at cond 2 with the level gate; `SUBQUEST_FINISHED_NOTIFY` reaches nothing in Java (10879 has no such event).
- **10881**: the two-of-three trust (F237's reading), the reward at cond 2 with the level gate.
- **10877**: the ten Hunters' Guild cards (`MonsterBook.xml` 64-103, 108-125, 135-138), the reward at cond 2 with the cards; F237's pages.
- **10874** otherwise: Leona's two faction buttons at cond 2, the reward at cond 3.
- **10858, 10859** (`kekropus_boss_quest.rs`): `getRandomPartyMemberState(killer, 1, 3, npc)` and the 1500 range without height, the reward at cond 2 with the level gate; Java's start button returns no page (`htmltext` stays null), the port shows 05 as meant.
- **10857** otherwise: the Giant Trackers' level 3 gate, Histie's steps.
- **10856**: Meldina's and Kekropus' steps, the reward at Histy.
- **10852**: the four nymph kinds at 300 and the sentinels at 100, killer only, the caps and the step.
- **10851**: the two samples (50 buds, 150 Apherus), killer only; Irene's steps.
- **10849**: the day and night ladles (99%, no cap, `isInsideRadius3D`), the four masters' steps in order.
- **10833**: Isabella, killer only; the reward at cond 2.
- **10832**: the 2% harpe calls (`addSpawn` with offset, two minutes, aggro on the killer), the 50% energies, the step when both are held (Java's `ON_PLAYER_ITEM_ADD` listener, done inline).
- **10831**: El Floato called at every kill of the eight spirits, 100 charges with the champion bonus (Java passes the NPC).
- **10830**: 100 charges at 50% with the champion bonus (Java passes the NPC).
- **10829**: Belas' sight moves cond 1 to 2; Ferin's button 2 → 4 (Java's extra `setCond(2)` is a no-op at 2), Cyphona's reward at 4.
- **10846**: Burnstein for the killer's party, no range (as Java).
- **10844**: the supply box (50% a supply, else a captain and two raiders titled "Supply Guards", two minutes), the twentieth supply moves the step; the box is deleted only when it is the box asked.
- **10843**: the scroll and the "Talk to Mimyu" message at the start, three scrolls at Mimyu.
- **10841**: Kelbim for the party within `AltPartyRange` in 3D. Java gives another piece at every Kelbim kill while the quest is on; the port only at cond 1. A quest item taken at the end; left.
- **10840, 10839, 10838, 10837**: the seal gate and its page, the counts (250, 200, 150 with ten naturalizers at >90, 40/60/60), the report forwarded to 10836 (Java's `ON_PLAYER_ITEM_ADD` there).
- **10848**: the Blackbird trust before the level (Java's condition order), 500 proofs at 100% with the champion bonus, the camp's steps.
- **10824**: three marks, the level gate, page 10 with the other three certificates.
- **10823**: the dual class of 100 and the four certificates; the Exalted rank.
- **10821**: 45,000 mentee's marks, the level gate, page 10.
- **10820**: the Warsmith page, the recipe and fragments again at cond 1 (Java gives them each time asked), the pendant for the certificate.

## Not reached

- Nothing in the thirty was left unread. The datapack gaps named on the plan's open list stay as they are: Merlot (10824) stands nowhere and nothing gives his marks.
