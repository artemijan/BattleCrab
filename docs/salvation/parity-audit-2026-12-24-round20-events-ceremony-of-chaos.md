# Parity audit 20: seasonal events, birthdays, Saving Santa, the Ceremony of Chaos and TvT (scripts batch 13)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `dist/game/data/scripts/`: `events/{BirthOfDraco,DandysDragonWeapons,EveTheFortuneTeller,FreyaCelebration,GiftOfVitality,Halloween,HappyHours,HeavyMedal,HungryHorse,HuntForSanta,LetterCollector,LoveYourGatekeeper,LoversJubilee,MasterOfEnchanting,RedLibra,RudolphsBlessing,ThePowerOfLove}/*.java`, `events/EventShrines.java`, `events/CharacterBirthday/CharacterBirthday.java`, `events/SavingSanta/SavingSanta.java`, `instances/CeremonyOfChaos/CeremonyOfChaos.java`, `custom/events/TeamVsTeam/TvT.java`, with the parts of `java/org/l2jmobius/gameserver/model/quest/LongTimeEvent.java` and `model/actor/Attackable.java` (`doEventDrop`) they lean on. Port = `crates/gameserver/src`: `scripts/{seasonal_events,saving_santa,tvt}.rs`, `game_loop/upkeep/{birthday,daily_tasks}.rs`, `game_loop/events/{long_time_event,ceremony_of_chaos,tvt}.rs`, `game_loop/combat/death/rewards.rs`, `config/ceremony_of_chaos.rs`, `model/event.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise the reason it was left.

Line numbers on the port side are from before this pass. The pass was built and passed clippy and `cargo dupes check`; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round20_events_ceremony_of_chaos_tests.rs`; none reads the wall clock (`world.forced_now_millis` pins the date).

The `LongTimeEvent` frame itself was compared in round 15 (`parity-audit-2026-12-23-round15-residences-minigames-seasonal.md` §9); this pass read the scripts on it and the drop hand-off.

## 1. The frame and the clock

1. **M: event drops went to the top damage dealer.** `Attackable.doItemDrop` hands `doEventDrop(lastAttacker, this)` the last attacker (or the top party's leader); the port gave the event items to the looter of the monster's own drops. **F** `rewards.rs` sends the event drops to the killer (or the top party's leader) and looks the party up per drop. Test `the_event_drop_goes_to_the_killing_blow`. (Backlog line removed.)
2. **M: the reuse waits and the daily checks read the wall clock.** Freya's potion, Master Yogi's scrolls, Eve's wait, the event drops' date window, the birthday check, Saving Santa's visits and the Ceremony's opening hours used `commons::util::now_millis()`, so no test could set the date. **F** they read `world.now_millis()` (the same clock outside tests). Test `freyas_potion_waits_on_the_games_clock`.
3. **M: event dates are read in UTC**, not the server's zone. Left: backlog (round 15).

## 2. The seasonal scripts

1. **M: any page of the event's folder opened.** Each script's `onEvent` answers its own `case "….htm"` list (Draco: 01, 04, 07, 08, 09, howtohatch, lyndraco, rewards; Eve: 8542, 8542-1; Hungry Horse, Letter Collector, The Power of Love, Red Libra: their lists); Halloween has no `onEvent`. The port echoed every `.htm` button. **F** `TownEvent.pages`; Gift of Vitality, Heavy Medal, Love Your Gatekeeper and Master of Enchanting echo as Java does. Test `a_page_off_the_scripts_list_answers_nothing`.
2. **M: Heavy Medal won 50 in 100.** `getRandom(100) > WIN_CHANCE` (50) loses, so a roll of 50 wins: 51 in 100. **F**. Test `heavy_medal_wins_on_fifty`.
3. **M: Jayce's shout reached the default range.** Master of Enchanting's `npc.broadcastSay` goes out to 1000 in Java's override; the port used the 1250 say. **F** `npc_say_within(…, 1000)`.
4. **M: NpcSay reach.** Java's `broadcastSay` reaches every player who knows the NPC; the port's say reaches 1250. Left: the port-wide pattern, not this batch's.
5. **M: Eve's Lucky Game.** Left: stays out (PLAN).
6. Compared and matching: Freya's one Adena (F262), the bouquet lines and gift; Gift of Vitality's levels and the buff list (each buff cast); Happy Hours; Hungry Horse's carrots and melodies; Hunt for Santa; Letter Collector's words and rewards; Love Your Gatekeeper; Lovers' Jubilee; Master of Enchanting's prices, the 24 scrolls and their six hours; Red Libra; Rudolph's Blessing; The Power of Love; Dandy's daily scroll and its reset; the event shrines.

## 3. Birthdays and Saving Santa

1. **M: Alegria walked in.** `addSpawn(ALEGRIA, …, isSummonSpawn = true)` shows the summon animation. **F** `show_summon_animation` on her. Test `alegria_appears_as_one_summoned`.
2. Compared and matching: the birthday mail and its days (leap day), the hat exchange, her two-minute stay; Saving Santa's turkey game (F262 line choice kept), the visits, the buffs, Thomas (a `Folk`: Java never reaches his aggro-range branch).

## 4. The Ceremony of Chaos

Java `CeremonyOfChaos.java` vs `game_loop/events/ceremony_of_chaos.rs`.

1. **V: the fight lasted five minutes.** Java's `update` counts down `getInstanceWorld().getRemainingTime()` (ten minutes, less the minute of the countdown) and ends the fight at zero; the port invented a five-minute fight. **F** the fight ends a second before the arena's time does; when the arena has less than the 30-second way home left, it gets a minute more (Java's `setDuration` in `stopFight`). `a_ceremony_ends_when_its_time_is_up` now waits the arena out. Test `the_ceremony_fights_on_the_arenas_clock`.
2. **M: the fight started a second late.** `time == 1` sends its line and starts the fight; the port waited a second more. **F**.
3. **M: the best killer was paid on a tie, and every top scorer.** Java pays `bestKillers.get(0)` in the winner's branch only. **F** one best killer, only beside a winner. Test `a_tied_ceremony_pays_no_best_killer`.
4. **M: the potions not drunk were taken away.** Java leaves the Attack, Magic and Defense items in the bag; the port destroyed them on the way home. **F** they stay; `a_ceremony_from_the_invitation_to_the_way_home` now sees the item kept.
5. **M: an observer went to the arena from his camera spot.** `preparePlayers` calls `leaveObserverMode()` before taking the return place. **F** `handle_observer_return` first.
6. **M: servitors are not hidden in the waiting room** (Java makes them invisible). Left: no invisible-servitor state in the port.
7. **M: the "0 sec" end line is not sent.** Left: cosmetic.
8. Compared and matching: the days and hours (`competitionDays` −1), registration and its refusals, the split into arenas, the names and bars, the marks and their monthly ruler, the waiting-room invulnerability, the death and watch mode, leaving, logging out, the way home.

## 5. TvT

Java `custom/events/TeamVsTeam/TvT.java` vs `game_loop/events/tvt.rs`, `scripts/custom/events/team_vs_team/tvt.rs`.

1. **V: the level floor was 76.** Salvation's `MINIMUM_PARTICIPANT_LEVEL` is 85. **F**. Test `tvt_takes_level_85`.
2. **V: the reward was 100,000 Adena.** Java's `REWARD` is 1,000,000. **F**; the two reward assertions in `tvt_tests.rs` follow.
3. **V: the buffer cast an older chronicle's set.** `BuffHeal` casts the seven melodies and sonatas, then the Harmony of the class (wizard for `isMageClass`, knight for `KNIGHT_GROUP`, else warrior), and answers `manager-combat.html` in combat. **F**. Test `the_tvt_buffer_refuses_a_fighter_with_its_page`.
4. **V: a forfeit went by the score.** `TEAM_FORFEIT` gives the match to the team left ("Team X won the event by forfeit!") whatever the score. **F**. Test `a_tvt_forfeit_goes_to_the_team_left`.
5. **V: the event's parties outlived it.** `TeleportOut` calls `leaveParty()`. **F**. Test `tvt_ends_with_no_party_and_nobody_frozen`.
6. **V: a stop left players frozen.** `eventStop` takes away the invulnerability, immobilisation and skill lock, servitors included. **F**. Same test.
7. **M: the registration's last minutes were not announced.** `RegistrationWarn:5..1`. **F** `ScheduledTask::TvtRegistrationWarn`, guarded by the phase and the event's generation. Test `tvt_announces_the_registrations_last_minutes`.
8. **M: no fight clock.** `ExSendUIEvent` (20 minutes, REMAINING_TIME) at the start, cleared at the scoreboard, at logout and at a stop while `IS_STARTED`; an inactive player kicked gets the clock cleared and the final scoreboard. **F**.
9. **J: registration was taken in any phase.** Java's `Participate` and `CancelParticipation` have no phase check, so a late sign-up was frozen out in the world at `EndFight`. **F** (J, fixed) both answer only during registration. Test `tvt_takes_no_registration_after_the_teleport`.
10. **M: leaving the headquarters cleared an invulnerability that was never set.** Java stops Ghost Walking (100000) on the way out. **F**.
11. **M: `canRegister`'s order.** Who failed two gates was told a different line. **F** Java's order.
12. **M: the countdown generation reset with the event.** A tick armed by the last event could match the next one's. **F** `TvtState::reset` keeps counting.
13. **M: a stopped event's phase timers (`TeleportToArena`, `StartFight`, `EndFight`, `ScoreBoard`, `TeleportOut`) stay armed and can reach a restarted one.** Left: they are singleton task variants the existing tests name; Java's `cancelQuestTimers` has no counterpart without changing them.
14. Compared and matching: the teams and parties (command channels past seven), the doors, the respawn and its Ghost Walking, the scores and scoreboard, the enemy headquarters bounce and the inactivity kick, the logout forfeit, the cron schedule.

## Behaviour changes other tests may see

- A Ceremony fight lasts the arena's time (about nine minutes), not five.
- The Ceremony potions stay in the bag.
- TvT needs level 85 and pays 1,000,000 Adena; `Participate` outside registration answers nothing.
- The event's drops go to the killer.

## Left

- Event dates in UTC (backlog, round 15).
- NpcSay reaches 1250, not everyone who knows the NPC (port-wide).
- Eve's Lucky Game (stays out).
- Ceremony: servitors not hidden in the waiting room; no "0 sec" line.
- TvT: a stopped event's phase timers can reach a restarted one.
