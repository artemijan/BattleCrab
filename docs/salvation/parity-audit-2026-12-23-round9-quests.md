# Parity audit 9: quests batch 4, Seven Signs, Rafforty's line to Freya, Beast Farm

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation` (quest paths below are under `dist/game/data/scripts/quests/`).
Port = `crates/gameserver/src/` (paths below are relative to it).
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Status (2026-12-23): all five M findings are fixed (**F**); of the 26 J findings 24 are changed to what Java means and two (193/198's all-or-nothing kill credit, 454's Ermian page for a new player) already were.

Covered: batch 4 of `coverage/quests.md`'s "Suggested next audits", 30 quests:
192, 193, 194, 196, 197, 198, 10292, 10293, 10294, 10295, 10296, 10283, 10284, 10285, 10286, 10287, 10288, 10289, 237, 238, 239, 240, 254, 278, 452, 454, 455, 457, 464, 10418.
The shared code they run on was read with them: the instance scripts `scripts/instances/ssq_elcadias_tent.rs`, `scripts/instances/ssq_hideout_of_the_dawn.rs` (198, 10292, 10296), `scripts/instances/ssq_library_of_sages.rs`, `scripts/instances/ssq_monastery_of_silence.rs`, `scripts/instances/jinia_guild_hideout.rs` and `scripts/instances/mithril_mine.rs`; none of them was changed.

Findings: V 0, M 5, J 26.

Most J findings are round 8's shape: Java's `onEvent` acts on whichever NPC the player last talked to (`RequestBypassToServer` → `processQuestEvent` checks only that the NPC is within reach), so a step or pay button sent by hand at another NPC moved the quest, paid, or had the wrong NPC cast, speak or spawn. Each such page is named after the NPC that shows it; the fix answers each state-changing button only at that NPC (`ctx.npc_id`). Buttons that only show a page were left as they are.

## 192 Seven Signs, Series of Doubt (`scripts/quests/q00192_seven_signs_series_of_doubt.rs`)

1. **J: the Unidentified Body refuses a low-level player with Croop's words.** Java `Q00192_SevenSignsSeriesOfDoubt` constructor (51-53) makes both Croop and the body start NPCs and gives `addCondMinLevel(MIN_LEVEL, "30676-04.html")` one page, Croop's ("Ach, off with ye!"), so a player under 79 who clicks the body gets Croop talking from a corpse. The body has its own page saying the same requirement (`32568-04.html`, which Java's talk shows it at CREATED/COMPLETED). Port `scripts/quests/q00192_seven_signs_series_of_doubt.rs:49` copied the single page. **F**: under 79 the body answers `32568-04.html`, Croop still `30676-04.html`. Test: `round9::a_q00192_body_refuses_with_its_own_page`.

Compared otherwise: every `onEvent` case (the `-02`/`-03` start, `video` at cond 1 with movie 8 and the 32 s `back` timer, which F203 made timer-only, Croop's `-10`…`-14` at cond 6 with the necklace, Stan's `-02`…`-04` at 4, the body's `-02` at 5, Hector's `-02`/`-03` at 3 with the introduction, Hollint's `-02` and `reward` at 7 with the letter, level check and 52,518,015 XP / 5,817,677 SP, not repeatable) and every `onTalk` page per NPC and cond, including the no-quest message for a missing item.

## 193 Seven Signs, Dying Message (`scripts/quests/q00193_seven_signs_dying_message.rs`)

1. **M: Shilen's Evil Thoughts takes twice Java's hate.** Java `Q00193.onEvent` `fight` (162-178) gives the monster `addDamageHate(player, 0, 999)` and the ATTACK intention: 999 hate. Port `scripts/quests/q00193_seven_signs_dying_message.rs:170` (before the fix, three calls) called `npc_add_damage_hate(…, 999)` and then `npc_attack_player_desire`, which adds 999 again (and runs, so `npc_set_running` was also doubled): 1,998, so a party member's damage pulled it off the questing player later than in Java. **F**: only `npc_attack_player_desire` (run + 999 hate). Test: `round9::a_q00193_evil_thoughts_hate_the_player_999`.
2. **J (left, port already does what Java means): credit and the death line are all or nothing.** Java `onKill` (217-238): a solo killer standing beyond `ALT_PARTY_RANGE` of the monster (a servitor's kill) gets no sculpture, but the timers stop and the monster says its line with that name. The port's `retarget_random_party_member` range-checks the solo arm too and returns before the line. No step or item differs; not changed.

Compared otherwise: start conditions (79, 192 done, `30191-03.html`), the necklace on start, Cain's `-02`…`-05` at 1 with the necklace, Eric's herb at 2, `showmovie` (movie 9) at 3 with the herb, `fight` (Cain only, one at a time, F203), the heal timer (10–30 s, 600 range, skill 4065-8, ending with the fight), the 5-minute `despawn`, the kill at cond 4 (random party member, item, finish sound, cond 5), Cain's `-10`…`-12` at 5, Gustav's `reward` at 6 (level check, same XP/SP), every talk page.

## 194 Seven Signs, Mammon's Contract (`scripts/quests/q00194_seven_signs_mammons_contract.rs`)

1. **J: Colin's buttons work at any NPC.** Java `Q00194.onEvent` `32571-05.html`, `-07`, `-13`, `-15`, `-21`, `-23` (132-245) do `npc.setTarget(player); npc.doCast(TRANSFORMATION_…)` on whichever NPC the player last spoke to; sent by hand at Sir Gustav, Gustav casts the frog/child/native disguise and the step moves (3→4, 6→7, 9→10). Port `scripts/quests/q00194_seven_signs_mammons_contract.rs:131` (the new gate) took any NPC the same way. The F178/round-8 shape. **F**: every `32571-*` button is answered only at Colin (32571). Test: `round9::a_q00194_colins_buttons_only_at_colin`.

Compared otherwise: start (79, 193 done, `30760-05.html`), Gustav's `-03`/`-04` (middle sound) and `showmovie` (movie 10) at 1, the introduction at 2, Colin's three disguises (skills 6201/6202/6203, forms 111/112/124; put on again, taken off, hand-in with the form dropped), the frog's/Tess'/Kuta's items only in disguise (F203), Claudia's `-02`/`-03` at 12 (level check, 52,518,015 / 5,817,677), every talk page per cond and form.

## 196 Seven Signs, Seal of the Emperor (`scripts/quests/q00196_seven_signs_seal_of_the_emperor.rs`)

No findings. Compared: start (79, 195 done, `30969-08.html`), the `-02`…`-05` chain, `ssq_mammon` at cond 1 (Iason only, one merchant at a time, `30969-06`/`-07`, the 2-minute `DESPAWN` with its line), the merchant's first-talk page and his claim on the first player (`32584-01`/`-06`), his `-02`…`-05` (F203: his and his player's only; cond 2, timer cancelled, merchant gone), Iason's cond 2→3 on talk, Shunaiman's `-02`…`-07` at 3 (holy water, sword, the two system messages), the re-issue of a lost water or sword at 4 with the messages, `-11`…`-14` at 4 with four seals (all four quest items taken), Iason's `-13`/`-14` at 5, Wood's `finish` at 6 (level check, same XP/SP), the Court Magician's staff (one at a time, F203) and his system message. Java's `npc.setScriptValue(0)` on Iason at cond 2 clears a value nothing reads.

## 197 Seven Signs, the Sacred Book of Seal (`scripts/quests/q00197_seven_signs_the_sacred_book_of_seal.rs`)

1. **J: Lawrence's fight button shows nothing.** Java `Q00197.onEvent` `32595-04.html` (171-184) calls up the monster but never sets `htmltext`, so the button of `32595-03.html` answers with no page; `32595-04.html` ("What?! The Book of Seals?! A myth! … Kill it, quickly!") is the page it is named for and is never shown. Port `scripts/quests/q00197_seven_signs_the_sacred_book_of_seal.rs:120` copied it ("Java answers nothing here"). **F**: the page is shown when the fight starts; while Lawrence's monster still lives (the port's F203 one-at-a-time rule) the button answers his busy page `32595-05.html`, as his talk does. Test: `round9::a_q00197_lawrence_fight_shows_his_page`.
2. **M: the monster's hate doubled**, as 193's (Java 178-182 vs port `:141` before the fix). **F**: one `npc_attack_player_desire`. Same test.

Compared otherwise: start (79, 196 done, `32593-05.html`), Orven `-02`…`-04` at 1, Leopard at 2, Lawrence `-02`/`-03` at 3, the 5-minute `despawn`, the kill at cond 3 (sculpture, finish sound, cond 4), Lawrence `-06`…`-09` and Sophia `-02`…`-04` with the sculpture, Wood's `-08`/`-09` at 6 (level check, same XP/SP), every talk page.

## 198 Seven Signs, Embryo (`scripts/quests/q00198_seven_signs_embryo.rs`)

1. **J: Franz's farewell is said by whichever NPC the button reached.** Java `Q00198.onEvent` `32597-11.html` (152-163) takes the sculpture, sets cond 3 and has `npc` say "We will be with you always"; sent by hand at Wood it works there and Wood says it. Port `scripts/quests/q00198_seven_signs_embryo.rs:119` (the new gate) the same. **F**: Franz's `32597-*` buttons are answered only at Franz (32597); `fight` already was (F209). Test: `round9::a_q00198_franz_buttons_only_at_franz`.

Compared otherwise: start (79, 197 done, `32593-03.html`), the hideout entry and exit (`ssq_hideout_of_the_dawn.rs` vs `SSQHideoutOfTheDawn.java`, template 113), Jeina's first-talk page and `32617-02.html`, Franz's `-02`…`-04` at 1, `fight` (page `32597-05.html` always; one monster per hideout, F209; run + 999 hate; heal timer), the kill at cond 1 (sculpture, cond 2, line, monster removed, movie 14), Wood's reward on talk at 3 (level check, 315,108,090 XP / 34,906,059 SP, Dawn's Bracelet, 1,500,000 Ancient Adena), every talk page. Java's kill also plays the movie and says the line for a solo killer out of party range who gets no sculpture; as 193 item 2, the port's all-or-nothing is left.

## 10292 Seven Signs, Girl of Doubt (`scripts/quests/q10292_seven_signs_girl_of_doubt.rs`)

1. **J: the step buttons work at any NPC.** Java `Q10292_SevenSignsGirlOfDoubt.onEvent` checks only cond: `32597-07.html` at 100 (Franz, 1→2), `32784-03.html` at 114 (Elcadia, 2→3), `32784-08.html` at 132 (Elcadia: takes the ten marks, 4→5), `32784-14.html` at 151 (Elcadia, 6→7) and `30832-02.html` at 179 (Hardin, 7→8). Sent by hand at, say, Hardin in town, they skip the Hideout of the Dawn and Elcadia's tent. The port's `on_event` (95-117) gated them by cond only. **F**: each is answered only at its own NPC (`SPAWN` was already gated to Elcadia by F209). Tests: `round9::b_seven_signs_step_buttons_only_at_their_npc`, `round9::b_q10292_marks_go_only_to_elcadia`.

Compared and matching: the start conditions and refusal page `32593-03.htm`; Wood's pages (the completed page is `32593-02.htm`, F209); the Farm Bandit / Beast Devourer marks (`getRandomPartyMemberState(player, 3, 3, npc)`, 100 %, cap 10, cond 4 on the tenth); the two Creatures of the Dusk (60 s, both needed, per-player count); the subclass refusal and 10,000,000 / 1,000,000 reward. F209 still holds: one busy flag per tent, not one shared by every tent.

## 10293 Seven Signs, Forbidden Book of the Elmore-Aden Kingdom (`scripts/quests/q10293_seven_signs_forbidden_book.rs`)

1. **J: the step buttons work at any NPC.** Java `onEvent`: `32785-07.html` at 119 (Elcadia in the library, 4→5), `32861-04.html` / `-08.html` / `-11.html` at 146, 163, 172 (Sophia inside, 1→2, 3→4, 5→6) and `32809-02.html` at 181 (the first pile of books: gives Solina's biography, 6→7). The port (`on_event` 94-104) took them at any NPC. **F**: each is answered only at its own NPC. `REWARD` was already gated to Elcadia (F210). Tests: `round9::b_seven_signs_step_buttons_only_at_their_npc`, `round9::b_q10293_biography_only_from_the_pile`.

Compared and matching: the start conditions (`32784-11.htm`); Elcadia's, Elcadia-in-the-library's, Sophia's (outside and inside) and the five piles' pages per cond; Sophia's first-talk (`32863-01`/`-04`); the subclass refusal and 15,000,000 / 1,500,000 reward. `SSQLibraryOfSages`: entering at any of the three Sophias, Elcadia's follow timer (3 s, then 10 s, NpcStrings 1029351–1029354), `TELEPORT2` / `ENTER` / `exit`.

## 10294 Seven Signs, To the Monastery of Silence (`scripts/quests/q10294_seven_signs_to_the_monastery.rs`)

1. **J: Eris's step button works at any NPC.** Java `onEvent` `32792-03.html` (132) moves the quest from cond 1 to 2. The port (`on_event` 155) took it at any NPC; the reward button `32792-08.html` was already gated to Eris (F210). **F**: `32792-03.html` is answered only at Eris. Test: `round9::b_seven_signs_step_buttons_only_at_their_npc`.

Compared and matching: the start conditions (`32784-07.htm`); the four right books (F210: only at their own desk, once, at cond 2), their effects (the 22 s `SPAWN_MOBS`, Vampiric Rage, Jude and Solina with Resist Holy, the closing movie once all four are read); the wrong desks; the watchers' `DONE1`–`DONE4` pages; Elcadia's buffs (F210: on the player); the Relic Guardian's cond 3; the 25,000,000 / 2,500,000 reward. `SSQMonasteryOfSilence`: rooms, `TELE2` and its 2 s movie, `EXIT`, Elcadia's follow lines (1029450–1029452, 1029552, 1029550 in a fight, with a random buff out of 6725/6728/6730), the guardians' barriers on first entry.

## 10295 Seven Signs, Solina's Tomb (`scripts/quests/q10295_seven_signs_solinas_tomb.rs`)

1. **M: an altar's relic comes without its sound, and its page comes again when the relic is already held.** Java `onEvent` `32857-02.html` … `32860-02.html` (164-202) call `giveItems(player, relic, 1, true)`, whose `true` plays `ITEMSOUND_QUEST_ITEMGET` (`Quest.giveItems` 5450-5495), and return the page only when the relic is given. The port's relic loop (`on_event` 258) gave the relic without the sound and answered the page every time. **F**: the sound plays with the relic, and the page comes only when the relic is given. Test: `round9::b_q10295_altar_relic_comes_once_with_its_sound`.
2. **J: Solina's two step buttons work at any NPC in the monastery.** Java `onEvent` `32793-04.html` (300, cond 2 once the trap is beaten) and `32793-08.html` (309, cond 3) take any NPC. The port's `on_event` (243, 249) did the same. **F**: both are answered only at Solina's Evil Thoughts (32793). Test: `round9::b_q10295_solinas_buttons_only_at_solina`.

Compared and matching: the start (`addCondMinLevel(…, "")`, the port answers with the no-quest page, F210); `intro_movie` with its five event triggers and movie 26; `teleport_back` / `teleport_to_room` / `teleport_to_room_2`; the devices (F210: only with the relic); the guardians' four kills and movie 27; the trap (F210: once, 28 monsters, beaten with one left); the tomb's and devices' first-talk pages; Eris's pages (F210 order) and the 44,000,000 / 10,560 reward.

## 10296 Seven Signs, One Who Seeks the Power of the Seal (`scripts/quests/q10296_seven_signs_power_of_the_seal.rs`)

1. **J: the last three step buttons work at any NPC, the reward included.** Java `onEvent` `32784-03.html` (143, Elcadia, 3→4), `30832-03.html` (152, Hardin, 4→5) and `32597-03.html` (161, Franz: Certificate of Dawn, 70,000,000 / 16,800, quest done). The port (`on_event` 96-104) took them at any NPC; sent by hand at Hardin, the last one paid without the trip to Franz in the Hideout of the Dawn. **F**: each is answered only at its own NPC. Tests: `round9::b_seven_signs_step_buttons_only_at_their_npc`, `round9::b_q10296_franz_pays_only_at_franz`.

Compared and matching: the start; `start_video_1` (movie 29, 60 s), `teleport_to_unknown` (cond 2, 10 s), `spawn_etis`, Etis's death (movie 30, Elcadia gone for 60 s), `exit_instance` (F210: only after Etis); the pages of Eris, Elcadia (tent and monastery), Hardin, Wood and Franz.

## 10418 The Immortal Pirate King (`scripts/quests/q10418_the_immortal_pirate_king.rs`)

1. **J: the reward button pays at any NPC.** Java `Q10418_TheImmortalPirateKing.onEvent` `30121-07.html` (80) pays 359,064 adena and 34,720,560 / 41,664 with no check of its own; F206 gated it to cond 2, but a hand-sent press at any other NPC still paid (port `on_event` 57). **F**: answered only at Jeronin. Test: `round9::b_q10418_jeronin_pays_only_at_jeronin`.

Compared and matching: levels 83–90 and `30121-00.htm`; the pages per state; Zaken's (29181) kill credit (`executeForEachPlayer` with party, no command channel, `ALT_PARTY_RANGE` in 3D, cond 1 only).

## 10283 Request of Ice Merchant (`scripts/quests/q10283_request_of_ice_merchant.rs`)

No findings. Compared Java `Q10283_RequestOfIceMerchant` whole: start (115 done, 82+, `32020-00.htm` refusal), Rafforty's steps, Kier's `spawn` (one Jinia at a time, 180 s), Jinia's first talk (`32760-10.html` in a hideout, `32760-01.html` at cond 2), her reward (190,000 adena, 627,000/50,300) and walk-off. F176 and F207 stand (the sculpture is free once she has answered; she walks off; Rafforty's and Jinia's buttons gated to their step and NPC).

## 10284 Acquisition of Divine Sword (`scripts/quests/q10284_acquisition_of_divine_sword.rs`, `scripts/instances/jinia_guild_hideout.rs`, `scripts/instances/mithril_mine.rs`)

1. **J: Jinia's story and farewell buttons work at any NPC.** Java `Q10284.onEvent` `32760-02c.html` / `32760-03c.html` / `32760-04c.html` (`set("ex1..3", 1)`) and `32760-07.html` (cond 3, memo state 2, `finishInstance`) check only the memo state, so sent by hand at Rafforty they tell the stories and end the hideout step without Jinia. Port `scripts/quests/q10284_acquisition_of_divine_sword.rs:92,113` (before the fix) did the same. **F**: they are answered only at Jinia (32760). Test: `round9::c_q10284_jinias_buttons_only_at_jinia`.

Compared and matching: start (10283 done, 82+, `32020-04.html`), the story pages and `another_story` letters a–g, `exit_instance`, Krun/Tarun pages by level and memo state, the reward (296,425 adena, 921,805/82,230) at Krun, Tarun or Kegor. Mithril Mine (`MithrilMine.java`): Krun/Tarun's antidote and cond 4, Kegor's feed (cond 5, `TIMER` 3 s, `BUFF` 3.5 s then every 30 s within 1,000), the five `attackers` and memo state 3/cond 6, `FINISH` (3 s, follow, line 1801099), his death line 1801098 and `finishInstance(1)`, the first-talk pages and reward. F207 stands (every attacker's death counts). Jinia Guild Hideout 1–4: the instance XMLs' level 82 and quest conditions, cond 2 on first entry; F207's re-entry stands.

## 10285 Meeting Sirra (`scripts/quests/q10285_meeting_sirra.rs`)

1. **J: the hideout's step buttons work at any NPC.** Java `Q10285.onEvent` `32760-02.html`, `32761-02.html`, `32760-06.html`, `32760-12.html`, `32760-13.html` check only memo state and `ex`; sent by hand at the wrong NPC they move the step (Kegor's at Jinia, Jinia's at Kegor or Rafforty). `32760-06.html` at Rafforty spawns Sirra with `npc.getInstanceId()` 0, so outside the hideout, in the open world at the hideout's coordinates, with no despawn. Port `scripts/quests/q10285_meeting_sirra.rs:92-123` (before the fix) did the same (only `32762-08.html` was gated to Sirra). **F**: each is answered only at the NPC whose page carries it (Jinia 32760, Kegor 32761). Test: `round9::c_q10285_hideout_steps_only_at_their_npc`.
2. **M: "Leave the Hall" showed no page.** Java `32760-14.html` (memo state 2) teleports the player out and returns the page ("Good luck to you!"). Port `scripts/quests/q10285_meeting_sirra.rs:124-129` (before the fix) teleported and answered nothing. **F**: the page comes with the exit. Test: `round9::c_q10285_leave_the_hall_shows_the_farewell`.

Compared and matching: start (10284 done, 82+, `32020-04.htm`), every `ex` page by NPC, Sirra's `32762-0x` pages and her leaving (`deleteMe`), the steward's cond 8 and `TELEPORT` (F207: memo state 2 and the steward), Jinia at the gate's pages, Rafforty's reward at memo state 3 (283,425 adena, 939,075/83,855). F208 stands (`32760-13.html` keeps the hideout so its button can answer; Jinia repeats it at memo state 2). The Ice Queen's Castle hand-off (`IceQueensCastle.TIMER_PC_LEAVE`: memo state 3, cond 10) was checked; F207's memo-state-2 gate stands.

## 10286 Reunion with Sirra (`scripts/quests/q10286_reunion_with_sirra.rs`)

1. **J: the hideout's step buttons work at any NPC.** Java `Q10286.onEvent` `32760-05.html` (spawns Sirra with the NPC's instance, cond 3), `32762-04.html` (five Black Frozen Cores, cond 4) and `32760-07.html` (memo state 2) check only memo state and `ex`; at Rafforty `32760-05.html` spawns Sirra in the open world, and Sirra's cores come at Jinia. Port `scripts/quests/q10286_reunion_with_sirra.rs:86,93,100` (before the fix) did the same. **F**: answered only at Jinia (32760) or Sirra (32762). Test: `round9::c_q10286_hideout_steps_only_at_their_npc`.

Compared and matching: start (10285 done, 82+), Jinia's and Sirra's pages by `ex`, Jinia at the gate's reward at memo state 10 (2,152,200/181,070). `32760-08.html` is empty in the datapack (Java's own `TODO: missing`), so the port's silent exit is kept. F208 stands (cond 5 with `32760-07.html`). The battle hand-offs (`IceQueensCastleBattle`: cond 5→6, `killFreya` cond 6→7 with memo state 10) and Jinia's AI (`32781-09`/`-01`/`-02` pages, one Frozen Core) were checked.

## 10287 Story of Those Left (`scripts/quests/q10287_story_of_those_left.rs`)

1. **J: Jinia's and Kegor's step buttons work at either NPC.** Java `Q10287.onEvent` `32760-03.html` (`ex1`, cond 3) and `32761-03.html` (`ex2`, cond 4) check only memo state and `ex`; each can be sent at the other NPC. Port `scripts/quests/q10287_story_of_those_left.rs:71,82` (before the fix) did the same. **F**: answered only at Jinia (32760) and Kegor (32761). Test: `round9::c_q10287_hideout_steps_only_at_their_npc`.

Compared and matching: start (10286 done, 82+, `32020-03.htm`), Jinia's and Kegor's pages, Jinia's cond 5/memo state 2 on talk, the six Forgotten Scroll buttons (`rewardItems`, `32020-09.html`) at memo state 2. `32760-06.html` is empty (Java `TODO`), kept silent; F208 stands.

## 10288 Secret Mission (`scripts/quests/q10288_secret_mission.rs`)

1. **J: Aquilani's and Greymore's buttons work at any NPC.** Java `Q10288.onEvent` `32780-03.html` (cond 2) and `32757-03.html` (106,583 adena, 417,788/46,320, quest done) check only cond and the letter, so the pay button sent by hand at Dominic or Aquilani finishes the quest without Greymore inside the monastery. Port `scripts/quests/q10288_secret_mission.rs:64,69` (before the fix) did the same. **F**: answered only at Aquilani (32780) and Greymore (32757). Test: `round9::c_q10288_letter_buttons_only_at_their_npc`.

Compared and matching: Dominic's pages (`31350-02b.html` under 82), the start (F176: level and state, one letter), Aquilani's first talk (`32780-05.html` once done) and `teleport`, the talk pages by cond and letter.

## 10289 Fade to Black (`scripts/quests/q10289_fade_to_black.rs`)

No findings. Compared: start (10288 done, 82+), `32757-06.html`'s page choice, the 20 recipe buttons with their adena and the Darkness-mark exp (55,983/136,500 each), Anays's kill credit (`getRandomPartyMemberState(killer, -1, 3)` with cond < 3, range check of the pick, one lucky member of the whole party), talk pages. F207 stands (a Darkness holder can still win Splendor; Java's duplicate Boots recipe for `24` and the Vesper helmet ids for `28`–`30` corrected).

## 237 Winds of Change (`scripts/quests/q00237_winds_of_change.rs`)

1. **J: every step and reward button works at any NPC.** Java `Q00237_WindsOfChange.onEvent` (61-171) acts on whatever NPC the player last stood by: `30969-05.html` (cond 1→2), `30897-03.html`, `30925-03.html`, `30969-09/10.html` (the letter of the player's choice) and the two reward buttons `32641-02.html` / `32643-02.html` (adena, exp, the Vicinity of Fos or Support Certificate, quest done) move or finish the quest sent by hand at any NPC, so the walks to Iason, Roman, Morelyn, Helvetica and Athenia can all be skipped. Port `q00237_winds_of_change.rs` `on_event` did the same (F205 gated the rewards by cond only). Every page of the quest is named after its NPC's id. **F**: an event is answered only at the NPC whose id starts its name. Test: `round9::d_buttons_answer_only_at_their_npc`.

Compared and matching besides: the start (F176 gate), the `30969-02.html` letter take, the cond pages of all six NPCs, Helvetica's and Athenia's completed pages with the 238/239 checks, the rewards (213,876 adena, 892,773 exp / 60,012 SP).

## 238 Success/Failure of Business (`scripts/quests/q00238_success_failure_of_business.rs`)

1. **J: the buttons work at any NPC.** Java `Q00238.onEvent` (64-98): `32641-06.html` (cond 2→3) and the start `32641-03.html` are answered wherever the player stands. Port `on_event` the same. **F**: answered only at Helvetica (32641). Test: `round9::d_buttons_answer_only_at_their_npc`.

Compared and matching besides: start conditions and refusal pages (`32641-10` after 239, `32641-00`), F205's piece take at the button, kill credit (`getRandomPartyMember(killer, 1|3)`, 80% for a fragment, caps 10/20, the roll after the pick), reward (283,346 adena, 1,319,736 exp / 103,553 SP, the Vicinity of Fos taken).

## 239 Won't You Join Us (`scripts/quests/q00239_wont_you_join_us.rs`)

1. **J: the buttons work at any NPC.** Java `Q00239.onEvent` (64-98), as 238's: `32643-07.html` (cond 2→3) and the start. **F**: answered only at Athenia (32643). Test: `round9::d_buttons_answer_only_at_their_npc`.

Compared and matching besides: as 238, with the Waste Landfill Machines, Suppressors and Exterminators, `32643-12` after 238, `-05`/`-08` pages when some pieces are carried, the Support Certificate taken.

## 240 I'm the Only One You Can Trust (`scripts/quests/q00240_im_the_only_one_you_can_trust.rs`)

1. **J: the start button works at any NPC.** Java `Q00240.onEvent` (70-84) returns the event and starts the quest on `32640-3.htm` wherever the player stands. Port the same (F176 checked state and level only). **F**: the pages are answered only at Kintaijin (32640). Test: `round9::d_start_buttons_answer_only_at_their_npc`.

Compared and matching besides: the level (81), kill credit (`getRandomPartyMember(player, 1)`, one fang a kill, cond 2 at 25), the reward (147,200 adena, 589,542 exp / 36,800 SP), the pages.

## 254 Legendary Tales (`scripts/quests/q00254_legendary_tales.rs`)

1. **J: the Vesper reward and the other buttons work at any NPC.** Java `Q00254.onEvent` (143-229): the item-id buttons of `30754-08.html` pay the chosen Vesper weapon and finish the quest, and `30754-05.html` starts it, at any NPC. Port the same. **F**: answered only at Gilmore (30754). Test: `round9::d_buttons_answer_only_at_their_npc`.

Compared and matching besides: the seven dragons' bit mask (`raids`), the boss pages `-16`…`-28`, the talk pages by cond and skull count, F202's party range on the skull, the eleven Vespers.

## 278 Home Security (`scripts/quests/q00278_home_security.rs`)

1. **J: the reward button works at any NPC.** Java `Q00278.onEvent` (55-139): `31537-07.html` draws the enchant-scroll/crystal reward and ends the quest wherever the player stands. Port the same (F206 gated it by the 300 manes). **F**: answered only at Tunatun (31537). Test: `round9::d_buttons_answer_only_at_their_npc`.

Compared and matching besides: the reward table (13 bands), the kill credit (`getRandomPartyMemberState(player, 1, 3, npc)`; the Crazy Farm Ravager's 1–6 / 1–5 manes on a 486/1000 roll, the others' 85%; cap 300), the talk pages. Java answers any unknown event with its own name; the port answers nothing (no page in the folder is reached that way).

## 452 Finding the Lost Soldiers (`scripts/quests/q00452_finding_the_lost_soldiers.rs`)

1. **J: the corpse search works at any NPC, and deletes it.** Java `Q00452.onEvent` (53-89): every event at an NPC other than Jakan is the corpse search, ending in `npc.deleteMe()`; sent by hand at a town NPC at cond 1 it rolls the tag and deletes that NPC until its respawn. Port `on_event` (the `corpse-2.html` branch) the same. **F**: the search is answered only at the four Gracian Soldier corpses (32769–32772). Test: `round9::d_q452_search_only_at_a_corpse`.

Compared and matching besides: F206 (no tag, no cond 2), the daily reset, the reward (95,200 adena, 435,024 exp / 50,366 SP), the level-84 refusal.

## 454 Completely Lost (`scripts/quests/q00454_completely_lost.rs`)

1. **J: Ermian answers a new player with the soldier's pages.** Java `Q00454.onTalk` (423-474) runs the CREATED arm for any talk NPC, so Ermian (32736) shows `32738-01.htm` with its "Of course." button, read off his own NPC variables. Port `on_talk` answers the no-quest page at Ermian, which is what Java means. Left as is.

Compared and matching besides (F209's documented changes aside): the timers and their lines (NpcString 1801169–1801177: a minute, then every 150 s; the three left-behind whispers at 2 s checks; the seed-teleport bands 5000–6900 and 31000–32000, flat), Ermian found within 300 (3D, as `getVisibleObjectsInRange`), the say and the removal 2 s apart, the reward rolls in Java's order (group, chance, recipe-or-pieces), the pages and the daily reset. Ermian's `32736-02.html` on a failed escort reads like a thanks; Java shows it as written and so does the port.

## 455 Wings of Sand (`scripts/quests/q00455_wings_of_sand.rs`)

1. **J: the start button works at any NPC.** Java `Q00455.onEvent` (97-127) starts the quest on `32864-05.htm` wherever the player stands. **F**: answered only at the eight Separated Souls. Test: `round9::d_start_buttons_answer_only_at_their_npc`.
2. **M: the baby dragon's party range was measured in 3D from the centres.** Java `Q00455.actionForEachPlayer` (78-95, line 81) uses `LocationUtil.checkIfInRange(ALT_PARTY_RANGE, npc, player, false)`: flat, and widened by both collision radii. Port `on_kill` used `within_3d` with the bare range, so a party member on a ledge above or below the dragon, or at the range's edge beside a large one, got nothing. **F**: flat distance against the range plus both radii. Test: `round9::d_q455_party_range_is_flat`.

Compared and matching besides: the reward table (nine bands, `getRandom(min, max)` inclusive, rolls in Java's order, one draw per baby dragon), the daily reset, F202's started-only credit.

## 457 Lost and Found (`scripts/quests/q00457_lost_and_found.rs`)

1. **M: the exit marker was looked for in 3D.** Java `Q00457.onEvent` `CHECK` (119-160, line 149) ends the escort at an Escort Checker (32764) within `isInsideRadius2D(escort, 1000)`. Port `check` used `npcs_near(ESCORT_CHECKER, 1000)`, which measures height too; the markers stand at z -2888, about 500 above the monastery floors, so Gumiel had to be brought closer than Java asks. **F**: flat distance. Test: `round9::d_q457_gumiel_finds_the_exit_flat`.

Compared and matching besides (F176/F206 aside): the three lines and their timers (30 s, +10 s, 120 s), the left-behind whispers and the 5000 cut-off (3D, as `calculateDistance3D`), the 10-minute limit, the 1% spawn, the first-talk pages, the daily reset.

## 464 Oath (`scripts/quests/q00464_oath.rs`)

1. **J: Sophia's button works at any NPC.** Java `Q00464.onEvent` (92-170): `32596-04.html` names the friend, takes the book and gives the second one wherever the player stands; `32596-02/03.html` show anywhere. Port the same. **F**: those three are answered only at Sophia (32596). Test: `round9::d_buttons_answer_only_at_their_npc`.

Compared and matching besides: the strongbox drop chances (12 monsters, out of 1000), the strongbox start (level 82, daily), the eight friends' rewards (F206: only at the one named), the pages.
## Compared and found matching

- 192–198: start levels (79), prerequisite quests and refusal pages; every button of every html in the six quest folders exists in Java's `onEvent` and is answered at the same cond and item checks.
- Rewards: 52,518,015 XP / 5,817,677 SP for 192–197; 198's XP/SP, bracelet and Ancient Adena; all `exitQuest(false, true)` (one-time); `level_check.html` under 79 at the reward.
- 192–198: movies 8, 9, 10, 14 (`Movie` enum ids); timers (`back` 32 s, `heal` 10–30 s, `despawn` 5 min, `DESPAWN` 2 min); NPC strings.
- 192–198 kill credit: `getRandomPartyMember(player, cond)` with the party-range check (193 cond 4, 197 cond 3, 198 cond 1).
- `SSQElcadiasTent`: who is let in (F209's reading of `forbiddenBook == null` kept), Elcadia letting the player out.
- `SSQHideoutOfTheDawn`: Wood lets the player in, Jaina lets them out, with their pages.
- The NpcString ids of the library and monastery lines, checked against `NpcStringId.java`.
- 10283, 10289 whole; 10284–10288 apart from the findings above.
- `scripts/instances/mithril_mine.rs` against `instances/MithrilMine/MithrilMine.java` and `MithrilMine.xml`.
- `scripts/instances/jinia_guild_hideout.rs` against `instances/JiniaGuildHideout1`–`4` and their XMLs.
- 237–240, 254, 278, 452, 454, 455, 457, 464: datapack htmls byte-identical to Java's; every bypass in them leads to an event the port answers.
- 237–240, 254, 278, 452–464: rewards, counts, chances and caps, as listed per quest.
- Daily resets (452, 454, 455, 457, 464) and the repeatable exit of 278.

## Not reached

- `instances/SSQDisciplesNecropolisPast` (196's Seals of Binding, the Lilims and doors) and `SSQSanctumOftheLordsOfDawn`: instance scripts with their own coverage row, not read here beyond 196's hand-in.
- The instance templates' spawn lists and door states themselves (instance XML), beyond what the scripts name.
- Movie ids 24–30 against the client's movie table (taken as the port has them).
- The Ice Queen's Castle instances themselves (`ai/bosses/Freya/IceQueensCastle`, `IceQueensCastleBattle`, `FreyasSteward`, `Sirra`): only their hand-offs to 10285/10286 were read, not the fights.
- `getRandomPartyMember(player, cond)` (238, 239, 240) measures party members against the killer's target in Java and does not range-check a lone killer; the shared `QuestCtx::retarget_random_party_member` measures against the dead NPC in both cases. Shared engine helper, not changed here.
- 454's soldier rushing at players until struck (Java `onCreatureSee`/`onAttacked`): left out by the port on purpose (his template is neither a fighter nor attackable), not re-examined.
