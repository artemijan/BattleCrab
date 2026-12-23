# Coverage census: quests

Date: 2026-12-23. Java = L2J_Mobius `368d1d560b0`, `L2J_Mobius_05.0_Salvation/dist/game/data/scripts/quests/` (read with `git show` / `git ls-tree`). Port = `crates/gameserver/src/scripts/`.

**Method.** Every `.java` file under `quests/` was listed (586: 557 quest scripts, 26 in `not_done/`, and the helpers `LetterQuest`, `ThirdClassTransferQuest`, `QuestMasterHandler`). Lines are `git show … | wc -l`. The start level is read off `addCondLevel` / `addCondMinLevel` / `addCondMaxLevel`; a `*` marks one read off a `getLevel()` check or a `MIN_LEVEL` constant in the talk; "none (prev. quest)" means the only start condition is a finished quest. The port file is the one holding the quest's `QUEST_NAME` / html dir (shared family files included). Status comes from the audit trail:

- **audited**: compared line by line by one of: the S12 quest re-checks 1–3 (`PLAN_SALVATION.md`, 2026-12-08, the 28 Interlude-era ports); `parity-audit-2026-12-22.md` §D/§F with the quest lines of `parity-checked.md` (class change, Talking Island, noblesse); rounds 5 (`parity-audit-2026-12-23-round5-quests-{a,b}.md`) and 6 (`parity-audit-2026-12-23-round6-quests-{a,b,c,d}.md`). Round-6 refs carry a `*`: those four docs and their fixes are on the unmerged branches `worktree-agent-a03bcebe23f571290` (a), `-a54521f676a782aaf` (b), `-abba9c28f5edd793b` (c) and `-a3fc53d4587a2715c` (d).

- **partial**: only some parts compared. Either an F-entry of `PLAN_SALVATION.md` names the quest (the note gives the F-number; only that fault was compared), or the quest is one of the 177 of **F237** (commit `3a260a756`). F237 is a blanket pass, not an audit: it looked at every quest of the block for the same few faults (buttons that pay or move the quest at any step, kill credit for the killer's party only or counted twice, a step never set) and a test robot (`quest_robot_tests.rs`) had to finish each quest; it compared no drop rates, rewards or pages one by one. F176 (start buttons gated like the start NPC's offer, about seventy scripts) is counted only where it names the quest.

- **ported, not audited**: the port has it (S12 port batches 4–54), and no audit or F-entry names it.

- **not ported**: none. Every one of the 557 loaded quests has a port (the `quest_census` test holds the count).

- **n/a**: the 26 `not_done/` scripts. `QuestMasterHandler` loads them, but each is a 40-line stub with a start NPC and `addCondMinLevel(PLAYER_MAXIMUM_LEVEL)` and no steps; the port leaves them out on purpose (PLAN S12 "Quest scope"). Four quests in the main folder carry the same `// TODO: Not done.` mark in `QuestMasterHandler` (581–584); they are real scripts and are counted.

## Summary

| Status | Quests | Java lines |
|---|---:|---:|
| audited | 204 | 53,856 |
| partial | 291 | 65,671 |
| ported, not audited | 62 | 10,495 |
| n/a | 26 | 1,040 |
| not ported | 0 | 0 |
| **total (excl. n/a)** | **557** | **130,022** |

**Coverage** (audited + half of partial, n/a excluded): **62.7 %** of quests, **66.7 %** of Java lines.
103 of the audited quests (25,188 lines) are audited only by round 6, still unmerged; without them the figures would be about 54 % of quests and 57 % of lines (counting them as partial through F237 or their F-entries).

Helper classes (not counted above):

| Java file | Lines | Status | Port | Ref |
|---|---:|---|---|---|
| `LetterQuest.java` (base of 24 letter quests) | 261 | audited | `letter_quest.rs` | round5-quests-b (read with 10755, 10760, 10769, 10393) |
| `ThirdClassTransferQuest.java` (base of 10341–10346) | 382 | audited | `third_class_transfer_quest.rs` | parity-audit-2026-12-22 §D, parity-checked "Day of Destiny" |
| `QuestMasterHandler.java` (loader) | 1216 | n/a | `scripts::build_registry` (`scripts/mod.rs`) | loader only; the count is held by `crates/tools/tests/quest_census.rs` |

## All quests

| Java quest | Lines | Start level | Status | Port location | Audit ref / note |
|---|---:|---|---|---|---|
| Q00013_ParcelDelivery | 136 | 74+ | audited | `q00013_parcel_delivery.rs` | round5-quests-a |
| Q00015_SweetWhispers | 155 | 60+ | ported, not audited | `q00015_sweet_whispers.rs` | ported from Java in S12 batches |
| Q00016_TheComingDarkness | 285 | 62+ | partial | `q00016_the_coming_darkness.rs` | F192 (named fixes only) |
| Q00017_LightAndDarkness | 254 | 61+ | partial | `q00017_light_and_darkness.rs` | F192 (named fixes only) |
| Q00019_GoToThePastureland | 124 | 82+ | partial | `q00019_go_to_the_pastureland.rs` | F205 (named fixes only) |
| Q00020_BringUpWithLove | 144 | 82+* | audited | `q00020_bring_up_with_love.rs` | round5-quests-a |
| Q00031_SecretBuriedInTheSwamp | 221 | 66+ | audited | `q00031_secret_buried_in_the_swamp.rs` | round5-quests-a |
| Q00032_AnObviousLie | 300 | 45+* | audited | `q00032_an_obvious_lie.rs` | PLAN S12 re-check 1-3 (2026-12-08); round5-quests-a |
| Q00033_MakeAPairOfDressShoes | 207 | 85+* | audited | `q00033_make_a_pair_of_dress_shoes.rs` | PLAN S12 re-check 1-3 (2026-12-08); also F57-F60 |
| Q00034_InSearchOfCloth | 261 | 85+* | audited | `q00034_in_search_of_cloth.rs` | PLAN S12 re-check 1-3 (2026-12-08); also F57-F60 |
| Q00035_FindGlitteringJewelry | 205 | 85+* | audited | `q00035_find_glittering_jewelry.rs` | PLAN S12 re-check 1-3 (2026-12-08); also F57-F60 |
| Q00036_MakeASewingKit | 173 | 85+* | audited | `q00036_make_a_sewing_kit.rs` | PLAN S12 re-check 1-3 (2026-12-08); also F57-F60 |
| Q00037_MakeFormalWear | 272 | 85+* | audited | `q00037_make_formal_wear.rs` | PLAN S12 re-check 1-3 (2026-12-08); round5-quests-a |
| Q00040_ASpecialOrder | 211 | 85+ | audited | `q00040_a_special_order.rs` | round6-quests-a* |
| Q00042_HelpTheUncle | 224 | 25+ | audited | `q00042_help_the_uncle.rs` | PLAN S12 re-check 1-3 (2026-12-08) |
| Q00043_HelpTheSister | 227 | 26+ | audited | `q00043_help_the_sister.rs` | PLAN S12 re-check 1-3 (2026-12-08); also F57-F60 |
| Q00044_HelpTheSon | 222 | 24+ | audited | `q00044_help_the_son.rs` | PLAN S12 re-check 1-3 (2026-12-08); also F57-F60 |
| Q00061_LawEnforcement | 214 | 76+ | partial | `q00061_law_enforcement.rs` | F201 (named fixes only) |
| Q00109_InSearchOfTheNest | 179 | 81+ | audited | `q00109_in_search_of_the_nest.rs` | PLAN S12 re-check 1-3 (2026-12-08); also F61-F62 |
| Q00110_ToThePrimevalIsle | 147 | 75+ | audited | `q00110_to_the_primeval_isle.rs` | PLAN S12 re-check 1-3 (2026-12-08); also F61-F62, F176 |
| Q00111_ElrokianHuntersProof | 490 | 75+ | audited | `q00111_elrokian_hunters_proof.rs` | PLAN S12 re-check 1-3 (2026-12-08); round5-quests-a |
| Q00115_TheOtherSideOfTruth | 809 | 53+ | partial | `q00115_the_other_side_of_truth.rs` | F184 (named fixes only) |
| Q00119_LastImperialPrince | 161 | 74+* | partial | `q00119_last_imperial_prince.rs` | F197 (named fixes only) |
| Q00124_MeetingTheElroki | 292 | 75+* | audited | `q00124_meeting_the_elroki.rs` | PLAN S12 re-check 1-3 (2026-12-08); round5-quests-a |
| Q00125_TheNameOfEvil1 | 605 | 76+* | audited | `q00125_the_name_of_evil_1.rs` | PLAN S12 re-check 1-3 (2026-12-08); also F63-F65 |
| Q00126_TheNameOfEvil2 | 784 | 77+* | audited | `q00126_the_name_of_evil_2.rs` | PLAN S12 re-check 1-3 (2026-12-08); also F63-F65 |
| Q00128_PailakaSongOfIceAndFire | 388 | 49-55 | audited | `q00128_pailaka_song_of_ice_and_fire.rs` | round5-quests-a; also F245 |
| Q00129_PailakaDevilsLegacy | 290 | 61+* | partial | `q00129_pailaka_devils_legacy.rs` | F245 (named fixes only); F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q00134_TempleMissionary | 293 | 41+* | partial | `q00134_temple_missionary.rs` | F169, F170 (named fixes only) |
| Q00135_TempleExecutor | 389 | 41+* | partial | `q00135_temple_executor.rs` | F169, F170 (named fixes only) |
| Q00136_MoreThanMeetsTheEye | 371 | 50+* | partial | `q00136_more_than_meets_the_eye.rs` | F183 (named fixes only) |
| Q00137_TempleChampionPart1 | 230 | 35+ | audited | `q00137_temple_champion_part1.rs` | round5-quests-a |
| Q00138_TempleChampionPart2 | 328 | 36+ | partial | `q00138_temple_champion_part2.rs` | F170 (named fixes only) |
| Q00139_ShadowFoxPart1 | 204 | 37+* | partial | `q00139_shadow_fox_part1.rs` | F169, F170 (named fixes only) |
| Q00140_ShadowFoxPart2 | 265 | 42* | partial | `q00140_shadow_fox_part2.rs` | F170 (named fixes only) |
| Q00141_ShadowFoxPart3 | 221 | 42* | partial | `q00141_shadow_fox_part3.rs` | F169, F170 (named fixes only) |
| Q00142_FallenAngelRequestOfDawn | 348 | 43* | audited | `q00142_fallen_angel_request_of_dawn.rs` | round5-quests-a |
| Q00143_FallenAngelRequestOfDusk | 339 | 43* | audited | `q00143_fallen_angel_request_of_dusk.rs` | round5-quests-a |
| Q00144_PailakaInjuredDragon | 304 | 73-77 | partial | `q00144_pailaka_injured_dragon.rs` | F245 (named fixes only); F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q00146_TheZeroHour | 136 | 81+* | ported, not audited | `q00146_the_zero_hour.rs` | ported from Java in S12 batches |
| Q00149_PrimalMotherIstina | 161 | 90+ | partial | `q00149_primal_mother_istina.rs` | F229 (named fixes only) |
| Q00150_ExtremeChallengePrimalMotherResurrected | 151 | 97+ | partial | `q00150_extreme_challenge_primal_mother_resurrected.rs` | F229 (named fixes only) |
| Q00177_SplitDestiny | 355 | 80+* | audited | `q00177_split_destiny.rs` | round6-quests-a* |
| Q00180_InfernalFlamesBurningInCrystalPrison | 130 | 97+ | partial | `q00180_infernal_flames_burning_in_crystal_prison.rs` | F236 (named fixes only); F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q00181_DevilsStrikeBackAdventOfBalok | 163 | 97+ | partial | `q00181_devils_strike_back_advent_of_balok.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q00183_RelicExploration | 199 | 46+* | partial | `q00183_relic_exploration.rs` | F175, F176 (named fixes only) |
| Q00184_ArtOfPersuasion | 280 | 40+* | partial | `q00184_art_of_persuasion.rs` | F175, F176 (named fixes only) |
| Q00185_NikolasCooperation | 280 | 40+* | partial | `q00185_nikolas_cooperation.rs` | F175, F176 (named fixes only) |
| Q00186_ContractExecution | 225 | 41+* | partial | `q00186_contract_execution.rs` | F176 (named fixes only) |
| Q00187_NikolasHeart | 181 | 47+* | partial | `q00187_nikolas_heart.rs` | F176 (named fixes only) |
| Q00188_SealRemoval | 190 | 47+* | partial | `q00188_seal_removal.rs` | F176 (named fixes only) |
| Q00189_ContractCompletion | 216 | 48+* | partial | `q00189_contract_completion.rs` | F176 (named fixes only) |
| Q00190_LostDream | 201 | 42+* | partial | `q00190_lost_dream.rs` | F176 (named fixes only) |
| Q00191_VainConclusion | 224 | 48+* | partial | `q00191_vain_conclusion.rs` | F176 (named fixes only) |
| Q00192_SevenSignsSeriesOfDoubt | 316 | 79+ | partial | `q00192_seven_signs_series_of_doubt.rs` | F203 (named fixes only) |
| Q00193_SevenSignsDyingMessage | 351 | 79+ | partial | `q00193_seven_signs_dying_message.rs` | F203 (named fixes only) |
| Q00194_SevenSignsMammonsContract | 580 | 79+ | partial | `q00194_seven_signs_mammons_contract.rs` | F203 (named fixes only) |
| Q00195_SevenSignsSecretRitualOfThePriests | 354 | 79+ | audited | `q00195_seven_signs_secret_ritual_of_the_priests.rs` | round5-quests-a; also F203 |
| Q00196_SevenSignsSealOfTheEmperor | 378 | 79+ | partial | `q00196_seven_signs_seal_of_the_emperor.rs` | F203 (named fixes only) |
| Q00197_SevenSignsTheSacredBookOfSeal | 368 | 79+ | partial | `q00197_seven_signs_the_sacred_book_of_seal.rs` | F203 (named fixes only) |
| Q00198_SevenSignsEmbryo | 277 | 79+ | partial | `q00198_seven_signs_embryo.rs` | F209 (named fixes only) |
| Q00210_ObtainAWolfPet | 194 | 15+ | audited | `q00210_obtain_a_wolf_pet.rs` | PLAN S12 re-check 1-3 (2026-12-08); round5-quests-a |
| Q00237_WindsOfChange | 334 | 82+* | partial | `q00237_winds_of_change.rs` | F205 (named fixes only) |
| Q00238_SuccessFailureOfBusiness | 220 | 82+* | partial | `q00238_success_failure_of_business.rs` | F205 (named fixes only) |
| Q00239_WontYouJoinUs | 220 | 82+* | partial | `q00239_wont_you_join_us.rs` | F205 (named fixes only) |
| Q00240_ImTheOnlyOneYouCanTrust | 153 | 81+* | ported, not audited | `q00240_im_the_only_one_you_can_trust.rs` | ported from Java in S12 batches |
| Q00254_LegendaryTales | 276 | 80+* | partial | `q00254_legendary_tales.rs` | F202 (named fixes only) |
| Q00270_TheOneWhoEndsSilence | 460 | 82+* | audited | `q00270_the_one_who_ends_silence.rs` | round5-quests-a |
| Q00278_HomeSecurity | 194 | 82+* | partial | `q00278_home_security.rs` | F206 (named fixes only) |
| Q00310_OnlyWhatRemains | 170 | 81+* | ported, not audited | `q00310_only_what_remains.rs` | ported from Java in S12 batches |
| Q00337_AudienceWithTheLandDragon | 648 | 85+ | audited | `q00337_audience_with_the_land_dragon.rs` | round5-quests-a |
| Q00344_1000YearsTheEndOfLamentation | 395 | 48-55 | audited | `q00344_1000_years_the_end_of_lamentation.rs` | PLAN S12 re-check 1-3 (2026-12-08); round5-quests-a |
| Q00371_ShrieksOfGhosts | 230 | 59+* | partial | `q00371_shrieks_of_ghosts.rs` | F182 (named fixes only) |
| Q00386_StolenDignity | 849 | 58+* | partial | `q00386_stolen_dignity.rs` | F186 (named fixes only) |
| Q00420_LittleWing | 895 | 35+* | audited | `q00420_little_wing.rs` | PLAN S12 re-check 1-3 (2026-12-08); also F69 |
| Q00421_LittleWingsBigAdventure | 510 | 45+* | audited | `q00421_little_wings_big_adventure.rs` | PLAN S12 re-check 1-3 (2026-12-08); also F70 |
| Q00450_GraveRobberRescue | 186 | 80+* | audited | `q00450_grave_robber_rescue.rs` | round5-quests-a |
| Q00451_LuciensAltar | 180 | 80+ | audited | `q00451_luciens_altar.rs` | round5-quests-a |
| Q00452_FindingtheLostSoldiers | 143 | 84+* | partial | `q00452_finding_the_lost_soldiers.rs` | F206 (named fixes only) |
| Q00453_NotStrongEnoughAlone | 421 | 85+ | audited | `q00453_not_strong_enough_alone.rs` | round6-quests-a* |
| Q00454_CompletelyLost | 782 | 84+* | partial | `q00454_completely_lost.rs` | F209 (named fixes only) |
| Q00455_WingsOfSand | 248 | 80+* | partial | `q00455_wings_of_sand.rs` | F202 (named fixes only) |
| Q00456_DontKnowDontCare | 358 | 80+* | audited | `q00456_dont_know_dont_care.rs` | round5-quests-a |
| Q00457_LostAndFound | 251 | 82+* | partial | `q00457_lost_and_found.rs` | F206 (named fixes only) |
| Q00458_PerfectForm | 345 | 82+* | audited | `q00458_perfect_form.rs` | round6-quests-a* |
| Q00459_TheVillainOfTheUndergroundMineTeredor | 150 | 85+ | partial | `q00459_the_villain_of_the_underground_mine_teredor.rs` | F230 (named fixes only) |
| Q00460_PreciousResearchMaterial | 142 | 85+ | partial | `q00460_precious_research_material.rs` | F230 (named fixes only) |
| Q00462_StuffedAncientHeroes | 213 | 95+ | ported, not audited | `q00462_stuffed_ancient_heroes.rs` | ported from Java in S12 batches |
| Q00464_Oath | 316 | 82+* | partial | `q00464_oath.rs` | F206 (named fixes only) |
| Q00465_WeAreFriends | 167 | 88+ | partial | `q00465_we_are_friends.rs` | F217 (named fixes only) |
| Q00466_PlacingMySmallPower | 265 | 90+ | partial | `q00466_placing_my_small_power.rs` | F216 (named fixes only) |
| Q00468_BeLostInTheMysteriousScent | 211 | 90+ | partial | `garden_of_genesis_dailies.rs` | F217 (named fixes only) |
| Q00469_SuspiciousGardener | 167 | 90+ | partial | `garden_of_genesis_dailies.rs` | F217 (named fixes only) |
| Q00470_DivinityProtector | 170 | 60-64 | audited | `q00470_divinity_protector.rs` | round5-quests-a |
| Q00471_BreakingThroughTheEmeraldSquare | 131 | 97+ | audited | `q00471_breaking_through_the_emerald_square.rs` | round6-quests-a* |
| Q00472_ChallengeSteamCorridor | 132 | 97+ | audited | `q00472_challenge_steam_corridor.rs` | round6-quests-a* |
| Q00473_InTheCoralGarden | 131 | 97+ | audited | `q00473_in_the_coral_garden.rs` | round6-quests-a* |
| Q00474_WaitingForTheSummer | 190 | 60-64 | audited | `q00474_waiting_for_the_summer.rs` | round5-quests-a |
| Q00476_PlainMission | 238 | 65-69 | ported, not audited | `q00476_plain_mission.rs` | ported from Java in S12 batches |
| Q00482_RecertificationOfValue | 342 | 48+ | partial | `q00482_recertification_of_value.rs` | F180 (named fixes only) |
| Q00483_IntendedTactic | 187 | 48+ | partial | `q00483_intended_tactic.rs` | F181 (named fixes only) |
| Q00485_HotSpringWater | 164 | 70-74 | ported, not audited | `q00485_hot_spring_water.rs` | ported from Java in S12 batches |
| Q00488_WondersOfCaring | 166 | 75-79 | partial | `q00488_wonders_of_caring.rs` | F197 (named fixes only) |
| Q00489_InThisQuietPlace | 163 | 75-79 | ported, not audited | `q00489_in_this_quiet_place.rs` | ported from Java in S12 batches |
| Q00491_InNominePatris | 165 | 76-81 | partial | `q00491_in_nomine_patris.rs` | F200 (named fixes only) |
| Q00492_TombRaiders | 154 | 80+ | partial | `q00492_tomb_raiders.rs` | F202 (named fixes only) |
| Q00493_KickingOutUnwelcomeGuests | 189 | 95+ | ported, not audited | `seal_of_shilen_missions.rs` | ported from Java in S12 batches |
| Q00494_IncarnationOfGreedZellakaGroup | 145 | 85-89 | partial | `kartia_incarnations.rs` | F214 (named fixes only) |
| Q00495_IncarnationOfJealousyPellineGroup | 145 | 90-94 | audited | `kartia_incarnations.rs` | round6-quests-a*; also F214 |
| Q00496_IncarnationOfGluttonyKaliosGroup | 145 | 95-99 | audited | `kartia_incarnations.rs` | round6-quests-a*; also F214 |
| Q00497_IncarnationOfGreedZellakaSolo | 139 | 85-89 | partial | `kartia_incarnations.rs` | F214 (named fixes only) |
| Q00498_IncarnationOfJealousyPellineSolo | 139 | 90-94 | audited | `kartia_incarnations.rs` | round6-quests-a*; also F214 |
| Q00499_IncarnationOfGluttonyKaliosSolo | 139 | 95-99 | partial | `kartia_incarnations.rs` | F214 (named fixes only) |
| Q00500_BrothersBoundInChains | 264 | 85+ | audited | `q00500_brothers_bound_in_chains.rs` | round5-quests-a |
| Q00504_CompetitionForTheBanditStronghold | 40 | max lvl+ | n/a | — | Java `not_done/` stub: loaded by QuestMasterHandler but only a start NPC and `addCondMinLevel(PLAYER_MAXIMUM_LEVEL)`, no steps; not ported |
| Q00511_AwlUnderFoot | 142 | 85+ | partial | `q00511_awl_under_foot.rs` | F260 (named fixes only); F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q00512_BladeUnderFoot | 133 | 90+ | partial | `q00512_blade_under_foot.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q00551_OlympiadStarter | 273 | 75+* | partial | `q00551_olympiad_starter.rs` | F259 (named fixes only) |
| Q00553_OlympiadUndefeated | 198 | 75+* | audited | `q00553_olympiad_undefeated.rs` | round5-quests-a; also F259 |
| Q00561_BasicMissionHarnakUndergroundRuins | 227 | 85-87 | partial | `q00561_basic_mission_harnak_underground_ruins.rs` | F212 (named fixes only) |
| Q00562_BasicMissionAltarOfEvil | 282 | 85-88 | partial | `altar_and_fairy_missions.rs` | F212 (named fixes only) |
| Q00563_BasicMissionBloodySwampland | 196 | 86-90 | partial | `q00563_basic_mission_bloody_swampland.rs` | F212 (named fixes only) |
| Q00564_BasicMissionKartiasLabyrinthSolo | 217 | 85-97 | partial | `kartia_missions.rs` | F214 (named fixes only) |
| Q00565_BasicMissionFairySettlementWest | 283 | 88-92 | partial | `altar_and_fairy_missions.rs` | F213 (named fixes only) |
| Q00566_BasicMissionFairySettlementEast | 283 | 90-94 | partial | `altar_and_fairy_missions.rs` | F213 (named fixes only) |
| Q00567_BasicMissionIsleOfSouls | 269 | 93-94 | partial | `isle_of_souls_missions.rs` | F215 (named fixes only) |
| Q00568_SpecialMissionNornilsCave | 269 | 93-95 | partial | `isle_of_souls_missions.rs` | F215 (named fixes only) |
| Q00569_BasicMissionSealOfShilen | 183 | 94-96 | partial | `seal_of_shilen_missions.rs` | F215 (named fixes only) |
| Q00570_SpecialMissionKartiasLabyrinthParty | 214 | 87-99 | partial | `kartia_missions.rs` | F214 (named fixes only) |
| Q00571_SpecialMissionProofOfUnityFieldRaid | 198 | 86-88 | partial | `special_boss_missions.rs` | F213 (named fixes only) |
| Q00572_SpecialMissionProofOfCourageFieldRaid | 203 | 88-92 | partial | `special_boss_missions.rs` | F213 (named fixes only) |
| Q00573_SpecialMissionProofOfStrengthFieldRaid | 197 | 92-95 | partial | `special_boss_missions.rs` | F213 (named fixes only) |
| Q00574_SpecialMissionNornilsGarden | 148 | 93-96 | partial | `special_boss_missions.rs` | F213 (named fixes only) |
| Q00575_SpecialMissionFortuna | 40 | max lvl+ | n/a | — | Java `not_done/` stub: loaded by QuestMasterHandler but only a start NPC and `addCondMinLevel(PLAYER_MAXIMUM_LEVEL)`, no steps; not ported |
| Q00576_SpecialMissionDefeatSpezion | 142 | 90-94 | partial | `special_boss_missions.rs` | F213 (named fixes only) |
| Q00580_BeyondTheMemories | 219 | 85+ | partial | `q00580_beyond_the_memories.rs` | F212 (named fixes only) |
| Q00581_ThePurificationRitual | 220 | 85-95 | partial | `swampland_dailies.rs` | F212 (named fixes only) |
| Q00582_WashBloodWithBlood | 223 | 85-95 | partial | `swampland_dailies.rs` | F212 (named fixes only) |
| Q00583_MeaningOfSurvival | 221 | 86-96 | partial | `swampland_dailies.rs` | F212 (named fixes only) |
| Q00584_NeverSayGoodBye | 224 | 86-96 | partial | `swampland_dailies.rs` | F212 (named fixes only) |
| Q00585_CantGoAgainstTheTime | 169 | 88-98 | partial | `fairy_settlement_dailies.rs` | F213 (named fixes only) |
| Q00586_MutatedCreatures | 149 | 90-100 | partial | `fairy_settlement_dailies.rs` | F213 (named fixes only) |
| Q00587_MoreAggressiveOperation | 231 | 93-103 | ported, not audited | `isle_of_souls_dailies.rs` | ported from Java in S12 batches |
| Q00588_HeadOnCrash | 171 | 93-103 | partial | `isle_of_souls_dailies.rs` | F215 (named fixes only) |
| Q00617_GatherTheFlames | 235 | 74+* | audited | `q00617_gather_the_flames.rs` | PLAN S12 re-check 1-3 (2026-12-08); also F67 |
| Q00618_IntoTheFlame | 204 | 60+* | partial | `q00618_into_the_flame.rs` | F188 (named fixes only) |
| Q00620_FourGoblets | 1241 | 74-80 | audited | `q00620_four_goblets.rs` | PLAN S12 re-check 1-3 (2026-12-08); also F72-F74, F176 |
| Q00621_EggDelivery | 289 | 68+* | audited | `q00621_egg_delivery.rs` | round5-quests-a |
| Q00622_SpecialtyLiquorDelivery | 289 | 68+* | audited | `q00622_specialty_liquor_delivery.rs` | PLAN S12 re-check 1-3 (2026-12-08); also F68 |
| Q00623_TheFinestFood | 190 | 71+* | audited | `q00623_the_finest_food.rs` | PLAN S12 re-check 1-3 (2026-12-08); round5-quests-a |
| Q00627_HeartInSearchOfPower | 231 | 60+ | partial | `q00627_heart_in_search_of_power.rs` | F189 (named fixes only) |
| Q00631_DeliciousTopChoiceMeat | 222 | 82+* | audited | `q00631_delicious_top_choice_meat.rs` | round5-quests-a |
| Q00641_AttackSailren | 143 | 77+* | audited | `q00641_attack_sailren.rs` | PLAN S12 re-check 1-3 (2026-12-08) |
| Q00642_APowerfulPrimevalCreature | 162 | 75+* | audited | `q00642_a_powerful_primeval_creature.rs` | PLAN S12 re-check 1-3 (2026-12-08); round5-quests-a |
| Q00643_RiseAndFallOfTheElrokiTribe | 260 | 75+* | audited | `q00643_rise_and_fall_of_the_elroki_tribe.rs` | PLAN S12 re-check 1-3 (2026-12-08); also F66 |
| Q00645_GhostsOfBatur | 154 | 80+* | partial | `q00645_ghosts_of_batur.rs` | F202 (named fixes only) |
| Q00648_AnIceMerchantsDream | 381 | 53+* | partial | `q00648_an_ice_merchants_dream.rs` | F185 (named fixes only) |
| Q00655_AGrandPlanForTamingWildBeasts | 40 | max lvl+ | n/a | — | Java `not_done/` stub: loaded by QuestMasterHandler but only a start NPC and `addCondMinLevel(PLAYER_MAXIMUM_LEVEL)`, no steps; not ported |
| Q00662_AGameOfCards | 808 | 61+* | audited | `q00662_a_game_of_cards.rs` | PLAN S12 re-check 1-3 (2026-12-08); also F71 |
| Q00663_SeductiveWhispers | 540 | 50+ | partial | `q00663_seductive_whispers.rs` | F187 (named fixes only) |
| Q00665_BasicTrainingForHunterGuildMember | 280 | 85+ | partial | `q00665_basic_training_for_hunter_guild_member.rs` | F211 (named fixes only) |
| Q00666_HunterGuildMembersKnowledge | 188 | 85+ | partial | `hunter_guild_hunts.rs` | F211 (named fixes only) |
| Q00667_HowToCoverShilensEyes | 238 | 85+ | partial | `q00667_how_to_cover_shilens_eyes.rs` | F211, F233 (named fixes only) |
| Q00668_ABattleWithTheGiants | 177 | 85+ | partial | `hunter_guild_hunts.rs` | F211 (named fixes only) |
| Q00669_DesperateFightWithTheDragons | 176 | 85+ | partial | `hunter_guild_hunts.rs` | F211 (named fixes only) |
| Q00670_DefeatingTheLordOfSeed | 177 | 85+ | partial | `hunter_guild_hunts.rs` | F211 (named fixes only) |
| Q00671_PathToFindingThePast | 188 | 85+ | partial | `hunter_guild_hunts.rs` | F211 (named fixes only) |
| Q00672_ArchenemyEmbryo | 174 | 85+ | partial | `hunter_guild_hunts.rs` | F211 (named fixes only) |
| Q00673_BelethAmbition | 175 | 85+ | partial | `hunter_guild_hunts.rs` | F211 (named fixes only) |
| Q00674_ChangesInTheShadowOfTheMotherTree | 403 | 103+ | audited | `q00674_changes_in_the_shadow_of_the_mother_tree.rs` | round6-quests-c* |
| Q00675_WhatTheThreadOfThePastShows | 381 | 103+ | audited | `q00675_what_the_thread_of_the_past_shows.rs` | round6-quests-c* |
| Q00688_DefeatTheElrokianRaiders | 162 | 75+* | audited | `q00688_defeat_the_elrokian_raiders.rs` | PLAN S12 re-check 1-3 (2026-12-08); round5-quests-a |
| Q00726_LightWithinTheDarkness | 136 | 85+ | partial | `q00726_light_within_the_darkness.rs` | F260 (named fixes only); F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q00727_HopeWithinTheDarkness | 124 | 90+ | partial | `q00727_hope_within_the_darkness.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q00737_ASwordHiddenInASmile | 361 | 102+ | audited | `q00737_a_sword_hidden_in_a_smile.rs` | round6-quests-c* |
| Q00738_DimensionalExplorationOfTheUnworldlyVisitors | 171 | 95-106 | audited | `q00738_dimensional_exploration_of_the_unworldly_visitors.rs` | round6-quests-a* |
| Q00743_AtTheAltarOfOblivion | 238 | 102+ | audited | `q00743_at_the_altar_of_oblivion.rs` | round6-quests-c* |
| Q00744_TheAlligatorHunterReturns | 226 | 40-45 | partial | `q00744_the_alligator_hunter_returns.rs` | F172 (named fixes only) |
| Q00745_TheOutlawsAreIncoming | 276 | 46-55 | partial | `q00745_the_outlaws_are_incoming.rs` | F176, F177 (named fixes only) |
| Q00746_TheReasonOneCannotWait | 40 | max lvl+ | n/a | — | Java `not_done/` stub: loaded by QuestMasterHandler but only a start NPC and `addCondMinLevel(PLAYER_MAXIMUM_LEVEL)`, no steps; not ported |
| Q00747_DefendingTheForsakenPlains | 261 | 56-60 | partial | `q00747_defending_the_forsaken_plains.rs` | F176 (named fixes only) |
| Q00748_EndlessRevenge | 231 | 61-64 | partial | `q00748_endless_revenge.rs` | F193 (named fixes only) |
| Q00749_TiesWithTheGuardians | 348 | 88+ | partial | `q00749_ties_with_the_guardians.rs` | F217 (named fixes only) |
| Q00750_SevenFlowers | 40 | max lvl+ | n/a | — | Java `not_done/` stub: loaded by QuestMasterHandler but only a start NPC and `addCondMinLevel(PLAYER_MAXIMUM_LEVEL)`, no steps; not ported |
| Q00751_LiberatingTheSpirits | 193 | 95+ | partial | `q00751_liberating_the_spirits.rs` | F222 (named fixes only) |
| Q00752_UncoverTheSecret | 203 | 93+ | partial | `isle_of_souls_dailies.rs` | F215 (named fixes only) |
| Q00753_ReactingToACrisis | 215 | 93+ | partial | `isle_of_souls_dailies.rs` | F215 (named fixes only) |
| Q00754_AssistingTheRebelForces | 189 | 97+ | partial | `q00754_assisting_the_rebel_forces.rs` | F227 (named fixes only) |
| Q00755_InNeedOfPetras | 136 | 97+ | partial | `q00755_in_need_of_petras.rs` | F227 (named fixes only) |
| Q00756_TopQualityPetra | 142 | 97+ | partial | `q00756_top_quality_petra.rs` | F216, F227 (named fixes only) |
| Q00757_TriolsMovement | 213 | 97+ | audited | `q00757_triols_movement.rs` | round6-quests-a* |
| Q00758_TheFallenKingsMen | 225 | 97+ | audited | `q00758_the_fallen_kings_men.rs` | round6-quests-a* |
| Q00759_TheDwarvenNightmareContinues | 180 | 98+ | partial | `q00759_the_dwarven_nightmare_continues.rs` | F231 (named fixes only) |
| Q00760_BlockTheExit | 149 | 99+ | audited | `q00760_block_the_exit.rs` | round6-quests-a*; round6-quests-c* |
| Q00761_AssistingTheGoldenRamArmy | 204 | 65-70 | audited | `q00761_assisting_the_golden_ram_army.rs` | round5-quests-a |
| Q00762_AnOminousRequest | 233 | 65-70 | partial | `q00762_an_ominous_request.rs` | F196 (named fixes only) |
| Q00763_ADauntingTask | 222 | 70-75 | partial | `q00763_a_daunting_task.rs` | F196 (named fixes only) |
| Q00764_WeakeningTheVarkaSilenosForces | 264 | 76-80 | partial | `q00764_weakening_the_varka_silenos_forces.rs` | F201 (named fixes only) |
| Q00765_WeakeningTheKetraOrcForces | 264 | 76-80 | partial | `q00765_weakening_the_ketra_orc_forces.rs` | F201 (named fixes only) |
| Q00772_PurifyingSouls | 193 | 99+ | audited | `q00772_purifying_souls.rs` | round6-quests-a*; round6-quests-c* |
| Q00773_ToCalmTheFlood | 274 | 88-98 | ported, not audited | `fairy_settlement_dailies.rs` | ported from Java in S12 batches |
| Q00774_DreamingOfPeace | 206 | 90-100 | partial | `fairy_settlement_dailies.rs` | F213 (named fixes only) |
| Q00775_RetrievingTheChaosFragment | 379 | 99+ | audited | `q00775_retrieving_the_chaos_fragment.rs` | round6-quests-a*; round6-quests-c* |
| Q00776_SlayDarkLordEkimus | 153 | 95+ | audited | `q00776_slay_dark_lord_ekimus.rs` | round6-quests-a* |
| Q00777_SlayDarkLordTiat | 154 | 93-97 | partial | `q00777_slay_dark_lord_tiat.rs` | F235 (named fixes only) |
| Q00778_OperationRoaringFlame | 203 | 97+ | audited | `q00778_operation_roaring_flame.rs` | round6-quests-a* |
| Q00779_UtilizeTheDarknessSeedOfDestruction | 196 | 93-97 | partial | `q00779_utilize_the_darkness_seed_of_destruction.rs` | F235 (named fixes only) |
| Q00780_UtilizeTheDarknessSeedOfInfinity | 194 | 95+ | audited | `q00780_utilize_the_darkness_seed_of_infinity.rs` | round6-quests-a* |
| Q00781_UtilizeTheDarknessSeedOfAnnihilation | 211 | 85+ | audited | `q00781_utilize_the_darkness_seed_of_annihilation.rs` | round6-quests-a* |
| Q00782_UtilizeTheDarknessSeedOfHellfire | 212 | 97+ | ported, not audited | `q00782_utilize_the_darkness_seed_of_hellfire.rs` | ported from Java in S12 batches |
| Q00783_VestigeOfTheMagicPower | 274 | 99+ | audited | `q00783_vestige_of_the_magic_power.rs` | round6-quests-a* |
| Q00787_TheRoleOfAWatcher | 257 | 81-84 | audited | `q00787_the_role_of_a_watcher.rs` | round5-quests-a |
| Q00789_WaitingForPaagrio | 303 | 97-99 | partial | `q00789_waiting_for_paagrio.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q00790_ObtainingFerinsTrust | 370 | 102+ | audited | `q00790_obtaining_ferins_trust.rs` | round6-quests-c* |
| Q00792_TheSuperionGiants | 367 | 102+ | audited | `q00792_the_superion_giants.rs` | round6-quests-c* |
| Q00816_PlansToRepairTheStronghold | 427 | 101+ | audited | `q00816_plans_to_repair_the_stronghold.rs` | round6-quests-c* |
| Q00817_BlackAteliaResearch | 141 | 101+ | audited | `q00817_black_atelia_research.rs` | round6-quests-c* |
| Q00823_DisappearedRaceNewFairy | 363 | 102+ | audited | `q00823_disappeared_race_new_fairy.rs` | round6-quests-c* |
| Q00824_AttackTheCommandPost | 170 | 100+ | audited | `q00824_attack_the_command_post.rs` | round6-quests-c* |
| Q00826_InSearchOfTheSecretWeapon | 180 | 100+ | audited | `q00826_in_search_of_the_secret_weapon.rs` | round6-quests-c* |
| Q00827_EinhasadsOrder | 205 | 100+ | audited | `q00827_einhasads_order.rs` | round6-quests-c* |
| Q00828_EvasBlessing | 233 | 100+ | audited | `q00828_evas_blessing.rs` | round6-quests-c* |
| Q00829_MaphrsSalvation | 187 | 100+ | audited | `q00829_maphrs_salvation.rs` | round6-quests-c* |
| Q00830_TheWayOfTheGiantsPawn | 217 | 100+ | audited | `q00830_the_way_of_the_giants_pawn.rs` | round6-quests-c* |
| Q00831_SayhasScheme | 171 | 100+ | audited | `q00831_sayhas_scheme.rs` | round6-quests-c* |
| Q00833_DevilsTreasureTauti | 234 | none (prev. quest) | partial | `q00833_devils_treasure_tauti.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q00835_PitiableMelisa | 161 | none (prev. quest) | partial | `q00835_pitiable_melisa.rs` | F252 (named fixes only); F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q00836_RequestFromTheBlackbirdClan | 40 | max lvl+ | n/a | — | Java `not_done/` stub: loaded by QuestMasterHandler but only a start NPC and `addCondMinLevel(PLAYER_MAXIMUM_LEVEL)`, no steps; not ported |
| Q00837_RequestFromTheGiantTrackers | 40 | max lvl+ | n/a | — | Java `not_done/` stub: loaded by QuestMasterHandler but only a start NPC and `addCondMinLevel(PLAYER_MAXIMUM_LEVEL)`, no steps; not ported |
| Q00838_RequestFromTheMotherTreeGuardians | 40 | max lvl+ | n/a | — | Java `not_done/` stub: loaded by QuestMasterHandler but only a start NPC and `addCondMinLevel(PLAYER_MAXIMUM_LEVEL)`, no steps; not ported |
| Q00839_RequestFromTheUnworldlyVisitors | 40 | max lvl+ | n/a | — | Java `not_done/` stub: loaded by QuestMasterHandler but only a start NPC and `addCondMinLevel(PLAYER_MAXIMUM_LEVEL)`, no steps; not ported |
| Q00840_RequestFromTheKingdomsRoyalGuard | 40 | max lvl+ | n/a | — | Java `not_done/` stub: loaded by QuestMasterHandler but only a start NPC and `addCondMinLevel(PLAYER_MAXIMUM_LEVEL)`, no steps; not ported |
| Q00841_ContaminationContainment | 597 | 102+ | audited | `q00841_contamination_containment.rs` | round6-quests-c* |
| Q00842_CaptiveDemons | 313 | 100+ | audited | `q00842_captive_demons.rs` | round6-quests-a*; round6-quests-c* |
| Q00843_GiantEvolutionControl | 462 | 100+ | audited | `q00843_giant_evolution_control.rs` | round6-quests-a*; round6-quests-c* |
| Q00844_GiantsTreasure | 296 | 100+ | audited | `q00844_giants_treasure.rs` | round6-quests-a*; round6-quests-c* |
| Q00845_SabotageTheEmbryoSupplies | 370 | 101+ | audited | `q00845_sabotage_the_embryo_supplies.rs` | round6-quests-c* |
| Q00846_BuildingUpStrength | 719 | 101+ | audited | `q00846_building_up_strength.rs` | round6-quests-c* |
| Q00901_HowLavasaurusesAreMade | 226 | 76+* | partial | `q00901_how_lavasauruses_are_made.rs` | F201 (named fixes only) |
| Q00902_ReclaimOurEra | 244 | 80+ | partial | `q00902_reclaim_our_era.rs` | F202 (named fixes only) |
| Q00903_TheCallOfAntharas | 197 | 85+* | audited | `q00903_the_call_of_antharas.rs` | round6-quests-a* |
| Q00905_RefinedDragonBlood | 217 | 85+* | partial | `q00905_refined_dragon_blood.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q00906_TheCallOfValakas | 178 | 85+* | audited | `q00906_the_call_of_valakas.rs` | round6-quests-a* |
| Q00923_ShinedustExtraction | 366 | 100+ | audited | `q00923_shinedust_extraction.rs` | round6-quests-c* |
| Q00924_GiantOfTheRestorationRoom | 380 | 100+ | audited | `q00924_giant_of_the_restoration_room.rs` | round6-quests-c* |
| Q00926_30DaySearchOperation | 171 | 95-102 | audited | `q00926_30_day_search_operation.rs` | round6-quests-a* |
| Q00928_100DaySubjugationOperation | 215 | 100+ | audited | `q00928_100_day_subjugation_operation.rs` | round6-quests-c* |
| Q00929_SeekerRescue | 40 | max lvl+ | n/a | — | Java `not_done/` stub: loaded by QuestMasterHandler but only a start NPC and `addCondMinLevel(PLAYER_MAXIMUM_LEVEL)`, no steps; not ported |
| Q00930_DisparagingThePhantoms | 373 | 99+ | audited | `q00930_disparaging_the_phantoms.rs` | round6-quests-a* |
| Q00931_MemoriesOfTheWind | 350 | 102+ | audited | `q00931_memories_of_the_wind.rs` | round6-quests-c* |
| Q00932_SayhasEnergy | 314 | 102+ | audited | `q00932_sayhas_energy.rs` | round6-quests-c* |
| Q00937_ToReviveTheFishingGuild | 212 | 85+ | audited | `q00937_to_revive_the_fishing_guild.rs` | round6-quests-a* |
| Q00938_TheFishermansOtherHobby | 177 | 85+ | audited | `q00938_the_fishermans_other_hobby.rs` | round6-quests-a* |
| Q00985_AdventureGuildsSpecialRequestLv1 | 40 | max lvl+ | n/a | — | Java `not_done/` stub: loaded by QuestMasterHandler but only a start NPC and `addCondMinLevel(PLAYER_MAXIMUM_LEVEL)`, no steps; not ported |
| Q00986_AdventureGuildsSpecialRequestLv2 | 40 | max lvl+ | n/a | — | Java `not_done/` stub: loaded by QuestMasterHandler but only a start NPC and `addCondMinLevel(PLAYER_MAXIMUM_LEVEL)`, no steps; not ported |
| Q00987_AdventureGuildsSpecialRequestLv3 | 40 | max lvl+ | n/a | — | Java `not_done/` stub: loaded by QuestMasterHandler but only a start NPC and `addCondMinLevel(PLAYER_MAXIMUM_LEVEL)`, no steps; not ported |
| Q00988_AdventureGuildsSpecialRequestLv4 | 40 | max lvl+ | n/a | — | Java `not_done/` stub: loaded by QuestMasterHandler but only a start NPC and `addCondMinLevel(PLAYER_MAXIMUM_LEVEL)`, no steps; not ported |
| Q00989_AdventureGuildsSpecialRequestLv5 | 40 | max lvl+ | n/a | — | Java `not_done/` stub: loaded by QuestMasterHandler but only a start NPC and `addCondMinLevel(PLAYER_MAXIMUM_LEVEL)`, no steps; not ported |
| Q10273_GoodDayToFly | 187 | 75+* | partial | `q10273_good_day_to_fly.rs` | F197 (named fixes only) |
| Q10274_CollectingInTheAir | 178 | 75+* | ported, not audited | `q10274_collecting_in_the_air.rs` | ported from Java in S12 batches |
| Q10282_ToTheSeedOfAnnihilation | 134 | 85+ | partial | `q10282_to_the_seed_of_annihilation.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10283_RequestOfIceMerchant | 183 | 82+* | partial | `q10283_request_of_ice_merchant.rs` | F207 (named fixes only) |
| Q10284_AcquisitionOfDivineSword | 336 | 82+* | partial | `q10284_acquisition_of_divine_sword.rs` | F207 (named fixes only) |
| Q10285_MeetingSirra | 379 | 82+* | partial | `q10285_meeting_sirra.rs` | F207, F208 (named fixes only) |
| Q10286_ReunionWithSirra | 266 | 82+* | partial | `q10286_reunion_with_sirra.rs` | F208 (named fixes only) |
| Q10287_StoryOfThoseLeft | 247 | 82+* | partial | `q10287_story_of_those_left.rs` | F208 (named fixes only) |
| Q10288_SecretMission | 185 | 82+* | ported, not audited | `q10288_secret_mission.rs` | ported from Java in S12 batches |
| Q10289_FadeToBlack | 337 | 82+* | partial | `q10289_fade_to_black.rs` | F207 (named fixes only) |
| Q10290_LandDragonConqueror | 165 | 85+* | partial | `q10290_land_dragon_conqueror.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10291_FireDragonDestroyer | 162 | 85+* | partial | `q10291_fire_dragon_destroyer.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10292_SevenSignsGirlOfDoubt | 340 | 81+ | partial | `q10292_seven_signs_girl_of_doubt.rs` | F209 (named fixes only) |
| Q10293_SevenSignsForbiddenBookOfTheElmoreAdenKingdom | 405 | 81+ | partial | `q10293_seven_signs_forbidden_book.rs` | F210 (named fixes only) |
| Q10294_SevenSignsToTheMonasteryOfSilence | 453 | 81+ | partial | `q10294_seven_signs_to_the_monastery.rs` | F210 (named fixes only) |
| Q10295_SevenSignsSolinasTomb | 598 | 81+ | partial | `q10295_seven_signs_solinas_tomb.rs` | F210 (named fixes only) |
| Q10296_SevenSignsOneWhoSeeksThePowerOfTheSeal | 277 | 81+ | partial | `q10296_seven_signs_power_of_the_seal.rs` | F210 (named fixes only) |
| Q10297_GrandOpeningComeToOurPub | 257 | 99+ | partial | `q10297_grand_opening_come_to_our_pub.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10298_WastelandQueen | 40 | max lvl+ | n/a | — | Java `not_done/` stub: loaded by QuestMasterHandler but only a start NPC and `addCondMinLevel(PLAYER_MAXIMUM_LEVEL)`, no steps; not ported |
| Q10301_ShadowOfTerrorBlackishRedFog | 295 | 88+ | partial | `q10301_shadow_of_terror_blackish_red_fog.rs` | F216 (named fixes only) |
| Q10302_UnsettlingShadowAndRumors | 257 | 88+ | partial | `q10302_unsettling_shadow_and_rumors.rs` | F216 (named fixes only) |
| Q10303_CrossroadsBetweenLightAndDarkness | 275 | 90+* | partial | `q10303_crossroads_between_light_and_darkness.rs` | F216 (named fixes only) |
| Q10304_ForForgottenHeroes | 329 | 90+* | partial | `q10304_for_forgotten_heroes.rs` | F216, F221 (named fixes only) |
| Q10305_UnstoppableFutileEfforts | 164 | 88+ | partial | `q10305_unstoppable_futile_efforts.rs` | F216 (named fixes only) |
| Q10306_TheCorruptedLeader | 149 | 90+ | partial | `q10306_the_corrupted_leader.rs` | F216 (named fixes only) |
| Q10307_TheCorruptedLeaderHisTruth | 166 | 90+ | partial | `q10307_the_corrupted_leader_his_truth.rs` | F216 (named fixes only) |
| Q10310_TwistedCreationTree | 259 | 90+ | partial | `q10310_twisted_creation_tree.rs` | F216 (named fixes only) |
| Q10311_PeacefulDaysAreOver | 132 | 90+ | ported, not audited | `q10311_peaceful_days_are_over.rs` | ported from Java in S12 batches |
| Q10312_AbandonedGodsCreature | 161 | 90+ | partial | `q10312_abandoned_gods_creature.rs` | F216 (named fixes only) |
| Q10315_ToThePrisonOfDarkness | 163 | 90+ | partial | `q10315_to_the_prison_of_darkness.rs` | F217 (named fixes only) |
| Q10316_UndecayingMemoryOfThePast | 171 | 90+ | partial | `q10316_undecaying_memory_of_the_past.rs` | F217 (named fixes only) |
| Q10317_OrbisWitch | 127 | 95+ | partial | `q10317_orbis_witch.rs` | F217 (named fixes only) |
| Q10318_DecayingDarkness | 221 | 95+ | partial | `q10318_decaying_darkness.rs` | F217 (named fixes only) |
| Q10320_LetsGoToTheCentralSquare | 159 | <=20 | audited | `q10320_lets_go_to_the_central_square.rs` | round5-quests-b |
| Q10321_QualificationsOfTheSeeker | 117 | <=20 | audited | `q10321_qualifications_of_the_seeker.rs` | round5-quests-b |
| Q10330_ToTheRuinsOfYeSagira | 254 | 7-20 | audited | `q10330_to_the_ruins_of_ye_sagira.rs` | parity-audit-2026-12-22 §D/§F + parity-checked; round6-quests-b*; also F80 |
| Q10331_StartOfFate | 572 | 18+* | audited | `q10331_start_of_fate.rs` | parity-audit-2026-12-22 §D/§F + parity-checked; round6-quests-b* |
| Q10332_ToughRoad | 165 | 20-40 | audited | `q10332_tough_road.rs` | parity-audit-2026-12-22 §D/§F + parity-checked; round6-quests-b* |
| Q10333_DisappearedSakum | 264 | 18-40 | audited | `q10333_disappeared_sakum.rs` | parity-audit-2026-12-22 §D/§F + parity-checked; round6-quests-b* |
| Q10334_ReportingTheStatusOfTheWindmillHill | 123 | 22-40 | audited | `q10334_reporting_the_status_of_the_windmill_hill.rs` | parity-audit-2026-12-22 §D/§F + parity-checked; round6-quests-b* |
| Q10335_RequestToFindSakum | 283 | 23-40 | audited | `q10335_request_to_find_sakum.rs` | parity-audit-2026-12-22 §D/§F + parity-checked; round6-quests-b* |
| Q10336_DividedSakumKanilov | 177 | 27-40 | audited | `q10336_divided_sakum_kanilov.rs` | parity-audit-2026-12-22 §D/§F + parity-checked; round6-quests-b* |
| Q10337_SakumsImpact | 295 | 28-40 | audited | `q10337_sakums_impact.rs` | parity-audit-2026-12-22 §D/§F + parity-checked; round6-quests-b* |
| Q10338_SeizeYourDestiny | 246 | 85+ | audited | `q10338_seize_your_destiny.rs` | parity-audit-2026-12-22 §D/§F + parity-checked; also F176 |
| Q10341_DayOfDestinyHumansFate | 138 | 76+ | audited | `third_class_transfer_quest.rs` | parity-audit-2026-12-22 §D/§F + parity-checked |
| Q10342_DayOfDestinyElvenFate | 138 | 76+ | audited | `third_class_transfer_quest.rs` | parity-audit-2026-12-22 §D/§F + parity-checked |
| Q10343_DayOfDestinyDarkElfsFate | 138 | 76+ | audited | `third_class_transfer_quest.rs` | parity-audit-2026-12-22 §D/§F + parity-checked |
| Q10344_DayOfDestinyOrcsFate | 138 | 76+ | audited | `third_class_transfer_quest.rs` | parity-audit-2026-12-22 §D/§F + parity-checked |
| Q10345_DayOfDestinyDwarfsFate | 138 | 76+ | audited | `third_class_transfer_quest.rs` | parity-audit-2026-12-22 §D/§F + parity-checked |
| Q10346_DayOfDestinyKamaelsFate | 138 | 76+ | audited | `third_class_transfer_quest.rs` | parity-audit-2026-12-22 §D/§F + parity-checked |
| Q10351_OwnerOfHall | 150 | 95+ | partial | `q10351_owner_of_hall.rs` | F228 (named fixes only) |
| Q10353_CertificationOfValue | 254 | 48+ | partial | `q10353_certification_of_value.rs` | F181 (named fixes only) |
| Q10354_ResurrectedOwnerOfHall | 149 | 95+ | partial | `q10354_resurrected_owner_of_hall.rs` | F228 (named fixes only) |
| Q10355_BlacksmithsSoul1 | 329 | 99+ | partial | `q10355_blacksmiths_soul_1.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10356_BlacksmithsSoul2 | 380 | 99+ | partial | `q10356_blacksmiths_soul_2.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10358_DividedSakumPoslof | 223 | 33-40 | audited | `q10358_divided_sakum_poslof.rs` | round6-quests-b*; also F168 |
| Q10359_TracesOfEvil | 602 | 34-40 | audited | `q10359_traces_of_evil.rs` | round5-quests-b |
| Q10360_CertificationOfFate | 557 | 38+ | audited | `q10360_certification_of_fate.rs` | parity-audit-2026-12-22 §D/§F + parity-checked; round6-quests-b* |
| Q10362_CertificationOfTheSeeker | 221 | 9-20 | audited | `q10362_certification_of_the_seeker.rs` | round6-quests-b*; also F81 |
| Q10363_RequestOfTheSeeker | 152 | 11-20 | audited | `q10363_request_of_the_seeker.rs` | round5-quests-b |
| Q10364_ObligationsOfTheSeeker | 203 | 13-25 | audited | `q10364_obligations_of_the_seeker.rs` | round5-quests-b |
| Q10365_ForTheSearchdogKing | 165 | 15-25 | audited | `q10365_for_the_searchdog_king.rs` | round5-quests-b |
| Q10366_ReportOnTheSituationAtTheRuins | 179 | 17-25 | audited | `q10366_report_on_the_situation_at_the_ruins.rs` | round5-quests-b |
| Q10369_NoblesseSoulTesting | 670 | 75+ | audited | `q10369_noblesse_soul_testing.rs` | parity-audit-2026-12-22 §D/§F + parity-checked |
| Q10370_MenacingTimes | 313 | 76-81 | partial | `q10370_menacing_times.rs` | F200 (named fixes only) |
| Q10371_GraspThyPower | 214 | 76-81 | partial | `q10371_grasp_thy_power.rs` | F200 (named fixes only) |
| Q10372_PurgatoryVolvere | 195 | 76-81 | partial | `q10372_purgatory_volvere.rs` | F200 (named fixes only) |
| Q10373_ExploringTheDimensionSealingTheDimension | 114 | 95+ | partial | `q10373_exploring_the_dimension_sealing_the_dimension.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10374_ThatPlaceSuccubus | 281 | 80+ | partial | `q10374_that_place_succubus.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10375_SuccubusDisciples | 251 | 80+ | partial | `q10375_succubus_disciples.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10376_BloodyGoodTime | 254 | 80+ | partial | `q10376_bloody_good_time.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10377_TheInvadedExecutionGrounds | 241 | 95+ | partial | `q10377_the_invaded_execution_grounds.rs` | F222 (named fixes only) |
| Q10378_WeedingWork | 174 | 95+ | partial | `q10378_weeding_work.rs` | F222 (named fixes only) |
| Q10379_AnUninvitedGuest | 209 | 95+ | partial | `endrigos_hunts.rs` | F222 (named fixes only) |
| Q10380_TheExecutionersExecution | 198 | 95+ | partial | `endrigos_hunts.rs` | F222 (named fixes only) |
| Q10381_ToTheSeedOfHellfire | 165 | 97+ | partial | `q10381_to_the_seed_of_hellfire.rs` | F226 (named fixes only) |
| Q10382_DayOfLiberation | 132 | 97+ | partial | `q10382_day_of_liberation.rs` | F226 (named fixes only) |
| Q10383_FergasonsOffer | 177 | 97+ | partial | `q10383_fergasons_offer.rs` | F226 (named fixes only) |
| Q10384_AnAudienceWithTauti | 164 | 97+ | partial | `q10384_an_audience_with_tauti.rs` | F226 (named fixes only) |
| Q10385_RedThreadOfFate | 842 | 85+ | partial | `q10385_red_thread_of_fate.rs` | F246 (named fixes only) |
| Q10386_MysteriousJourney | 218 | 93+ | ported, not audited | `q10386_mysterious_journey.rs` | ported from Java in S12 batches |
| Q10387_SoullessOne | 222 | 93+ | partial | `q10387_soulless_one.rs` | F215 (named fixes only) |
| Q10388_ConspiracyBehindDoor | 151 | 97+ | partial | `q10388_conspiracy_behind_door.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10389_TheVoiceOfAuthority | 175 | 97+ | partial | `q10389_the_voice_of_authority.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10390_KekropusLetter | 352 | 40+* | partial | `q10390_kekropus_letter.rs` | F171 (named fixes only) |
| Q10391_ASuspiciousHelper | 177 | 40-46 | audited | `q10391_a_suspicious_helper.rs` | round5-quests-b; also F176 |
| Q10392_FailureAndItsConsequences | 184 | 40-46 | audited | `q10392_failure_and_its_consequences.rs` | round5-quests-b |
| Q10393_KekropusLetterAClueCompleted | 149 | 46+* | audited | `q10393_kekropus_letter_a_clue_completed.rs` | round5-quests-b |
| Q10394_MutualBenefit | 202 | 46-52 | audited | `q10394_mutual_benefit.rs` | round5-quests-b |
| Q10395_NotATraitor | 180 | 46-52 | audited | `q10395_not_a_traitor.rs` | round5-quests-b |
| Q10396_WitchOfSpores | 40 | max lvl+ | n/a | — | Java `not_done/` stub: loaded by QuestMasterHandler but only a start NPC and `addCondMinLevel(PLAYER_MAXIMUM_LEVEL)`, no steps; not ported |
| Q10397_KekropusLetterASuspiciousBadge | 153 | 52+* | ported, not audited | `q10397_kekropus_letter_a_suspicious_badge.rs` | ported from Java in S12 batches |
| Q10398_ASuspiciousBadge | 162 | 52-58 | partial | `q10398_a_suspicious_badge.rs` | F176 (named fixes only) |
| Q10399_TheAlphabetOfTheGiants | 151 | 52-58 | partial | `q10399_the_alphabet_of_the_giants.rs` | F176 (named fixes only) |
| Q10401_KekropusLetterDecodingTheBadge | 153 | 56+* | ported, not audited | `q10401_kekropus_letter_decoding_the_badge.rs` | ported from Java in S12 batches |
| Q10402_NowhereToTurn | 172 | 56-61 | partial | `q10402_nowhere_to_turn.rs` | F176 (named fixes only) |
| Q10403_TheGuardianGiant | 176 | 58-61 | partial | `q10403_the_guardian_giant.rs` | F176 (named fixes only) |
| Q10404_KekropusLetterAHiddenMeaning | 153 | 61+* | ported, not audited | `q10404_kekropus_letter_a_hidden_meaning.rs` | ported from Java in S12 batches |
| Q10405_KartiasSeed | 151 | 61-65 | ported, not audited | `q10405_kartias_seed.rs` | ported from Java in S12 batches |
| Q10406_BeforeDarknessBearsFruit | 164 | 61-65 | ported, not audited | `q10406_before_darkness_bears_fruit.rs` | ported from Java in S12 batches |
| Q10408_KekropusLetterTheSwampOfScreams | 159 | 65+* | ported, not audited | `q10408_kekropus_letter_the_swamp_of_screams.rs` | ported from Java in S12 batches |
| Q10409_ASuspiciousVagabondInTheSwamp | 135 | 65-70 | ported, not audited | `q10409_a_suspicious_vagabond_in_the_swamp.rs` | ported from Java in S12 batches |
| Q10410_EmbryoInTheSwampOfScreams | 188 | 65-70 | ported, not audited | `q10410_embryo_in_the_swamp_of_screams.rs` | ported from Java in S12 batches |
| Q10411_KekropusLetterTheForestOfTheDead | 159 | 65+* | ported, not audited | `q10411_kekropus_letter_the_forest_of_the_dead.rs` | ported from Java in S12 batches |
| Q10412_ASuspiciousVagabondInTheForest | 135 | 65-70 | ported, not audited | `q10412_a_suspicious_vagabond_in_the_forest.rs` | ported from Java in S12 batches |
| Q10413_EmbryoInTheForestOfTheDead | 217 | 65-70 | ported, not audited | `q10413_embryo_in_the_forest_of_the_dead.rs` | ported from Java in S12 batches |
| Q10414_KekropusLetterWithCourage | 159 | 70+* | ported, not audited | `q10414_kekropus_letter_with_courage.rs` | ported from Java in S12 batches |
| Q10415_KekropusLetterWithWisdom | 155 | 70+* | ported, not audited | `q10415_kekropus_letter_with_wisdom.rs` | ported from Java in S12 batches |
| Q10416_InSearchOfTheEyeOfArgos | 195 | 70-75 | ported, not audited | `q10416_in_search_of_the_eye_of_argos.rs` | ported from Java in S12 batches |
| Q10417_DaimonTheWhiteEyed | 153 | 70-75 | partial | `q10417_daimon_the_white_eyed.rs` | F195 (named fixes only) |
| Q10418_TheImmortalPirateKing | 136 | 83-90 | partial | `q10418_the_immortal_pirate_king.rs` | F206 (named fixes only) |
| Q10419_KekropusLetterKampfsWhereabouts | 159 | 76+* | ported, not audited | `q10419_kekropus_letter_kampfs_whereabouts.rs` | ported from Java in S12 batches |
| Q10420_TheVarkaSilenosSupporters | 210 | 76+ | ported, not audited | `q10420_the_varka_silenos_supporters.rs` | ported from Java in S12 batches |
| Q10421_AssassinationOfTheVarkaSilenosCommander | 141 | 76+ | ported, not audited | `q10421_assassination_of_the_varka_silenos_commander.rs` | ported from Java in S12 batches |
| Q10422_AssassinationOfTheVarkaSilenosChief | 154 | 76-80 | ported, not audited | `q10422_assassination_of_the_varka_silenos_chief.rs` | ported from Java in S12 batches |
| Q10423_EmbryoStrongholdRaid | 209 | 100+ | partial | `q10423_embryo_stronghold_raid.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10424_KekropusLetterBelosWhereabouts | 159 | 76+* | ported, not audited | `q10424_kekropus_letter_belos_whereabouts.rs` | ported from Java in S12 batches |
| Q10425_TheKetraOrcSupporters | 217 | 76-80 | ported, not audited | `q10425_the_ketra_orc_supporters.rs` | ported from Java in S12 batches |
| Q10426_AssassinationOfTheKetraOrcCommander | 147 | 76-80 | ported, not audited | `q10426_assassination_of_the_ketra_orc_commander.rs` | ported from Java in S12 batches |
| Q10427_AssassinationOfTheKetraOrcChief | 154 | 76-80 | partial | `q10427_assassination_of_the_ketra_orc_chief.rs` | F198 (named fixes only) |
| Q10442_TheAnnihilatedPlains1 | 125 | 99+ | partial | `q10442_the_annihilated_plains_1.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10443_TheAnnihilatedPlains2 | 166 | 99+ | partial | `q10443_the_annihilated_plains_2.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10444_TheOriginOfMonsters | 177 | 99+ | partial | `q10444_the_origin_of_monsters.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10445_AnImpendingThreat | 181 | 97+ | partial | `q10445_an_impending_threat.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10446_HitAndRun | 176 | 99+ | partial | `q10446_hit_and_run.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10447_TimingIsEverything | 174 | 99+ | partial | `q10447_timing_is_everything.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10450_ADarkAmbition | 135 | 99+ | partial | `q10450_a_dark_ambition.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10452_IsItEdible | 179 | 81+ | partial | `q10452_is_it_edible.rs` | F204 (named fixes only) |
| Q10453_StoppingTheWindDragon | 121 | 95+ | partial | `q10453_stopping_the_wind_dragon.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10454_FinalEmbryoApostle | 149 | 102+ | partial | `q10454_final_embryo_apostle.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10455_ElikiasLetter | 151 | 99+ | partial | `q10455_elikias_letter.rs` | F232 (named fixes only) |
| Q10456_OperationRescue | 155 | 99+ | partial | `q10456_operation_rescue.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10457_KefensisIllusion | 248 | 99+ | partial | `q10457_kefensis_illusion.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10459_ASickAmbition | 163 | 99+ | partial | `q10459_a_sick_ambition.rs` | F232 (named fixes only) |
| Q10460_ReturnOfTheAlligatorHunter | 172 | 40-46 | audited | `q10460_return_of_the_alligator_hunter.rs` | round5-quests-b |
| Q10472_WindsOfFateEncroachingShadows | 571 | 85+* | audited | `q10472_winds_of_fate_encroaching_shadows.rs` | parity-audit-2026-12-22 §D/§F + parity-checked; also F246 |
| Q10501_ZakenEmbroideredSoulCloak | 141 | 78+* | ported, not audited | `q10501_zaken_embroidered_soul_cloak.rs` | ported from Java in S12 batches |
| Q10502_FreyaEmbroideredSoulCloak | 151 | 82+* | ported, not audited | `q10502_freya_embroidered_soul_cloak.rs` | ported from Java in S12 batches |
| Q10503_FrintezzaEmbroideredSoulCloak | 142 | 80+* | ported, not audited | `q10503_frintezza_embroidered_soul_cloak.rs` | ported from Java in S12 batches |
| Q10504_JewelOfAntharas | 170 | 85+* | partial | `q10504_jewel_of_antharas.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10505_JewelOfValakas | 170 | 85+* | partial | `q10505_jewel_of_valakas.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10506_DianasRequest | 40 | max lvl+ | n/a | — | Java `not_done/` stub: loaded by QuestMasterHandler but only a start NPC and `addCondMinLevel(PLAYER_MAXIMUM_LEVEL)`, no steps; not ported |
| Q10521_QueenNavarisLetterVarkaSilenosBarracks | 144 | 76+* | ported, not audited | `q10521_queen_navaris_letter_varka_silenos_barracks.rs` | ported from Java in S12 batches |
| Q10522_TheDarkSecretOfVarkaSilenos | 235 | 76-80 | ported, not audited | `q10522_the_dark_secret_of_varka_silenos.rs` | ported from Java in S12 batches |
| Q10523_TheAssassinationOfTheVarkaSilenosCommander | 152 | 76-80 | ported, not audited | `q10523_the_assassination_of_the_varka_silenos_commander.rs` | ported from Java in S12 batches |
| Q10524_TheAssassinationOfTheVarkaSilenosCommanderChief | 158 | 76-80 | ported, not audited | `q10524_the_assassination_of_the_varka_silenos_commander_chief.rs` | ported from Java in S12 batches |
| Q10525_QueenNavarisLetterKetraOrcOutpost | 143 | 76+* | ported, not audited | `q10525_queen_navaris_letter_ketra_orc_outpost.rs` | ported from Java in S12 batches |
| Q10526_TheDarkSecretOfTheKetraOrcs | 245 | 76-80 | ported, not audited | `q10526_the_dark_secret_of_the_ketra_orcs.rs` | ported from Java in S12 batches |
| Q10527_TheAssassinationOfTheKetraOrcCommander | 153 | 76-80 | partial | `q10527_the_assassination_of_the_ketra_orc_commander.rs` | F199 (named fixes only) |
| Q10528_TheAssassinationOfTheKetraOrcChief | 159 | 76-80 | ported, not audited | `q10528_the_assassination_of_the_ketra_orc_chief.rs` | ported from Java in S12 batches |
| Q10529_IvoryTowersResearchSeaOfSporesJournal | 250 | 106+ | partial | `q10529_ivory_towers_research_sea_of_spores_journal.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10530_KekropusLetterTheDragonsTransition | 158 | 81+* | ported, not audited | `q10530_kekropus_letter_the_dragons_transition.rs` | ported from Java in S12 batches |
| Q10531_OddHappeningsAtDragonValley | 194 | 81-84 | partial | `q10531_odd_happenings_at_dragon_valley.rs` | F204 (named fixes only) |
| Q10532_UncoveringTheConspiracy | 190 | 81-84 | partial | `q10532_uncovering_the_conspiracy.rs` | F204 (named fixes only) |
| Q10534_HatchlingResearch | 153 | 81-84 | ported, not audited | `q10534_hatchling_research.rs` | ported from Java in S12 batches |
| Q10535_BlacksmithsSoul3 | 249 | 99+ | partial | `q10535_blacksmiths_soul_3.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10537_KamaelDisarray | 374 | 100+ | partial | `q10537_kamael_disarray.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10538_GiantsEvolution | 194 | 100+ | partial | `q10538_giants_evolution.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10539_EnergySupplyCutoffPlan | 191 | 100+ | partial | `q10539_energy_supply_cutoff_plan.rs` | F237 (named) (named fixes only); F237 blanket |
| Q10540_ThwartingMimirsPlan | 146 | 100+ | partial | `q10540_thwarting_mimirs_plan.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10541_TrainLikeTheRealThing | 283 | <=20 | audited | `q10541_train_like_the_real_thing.rs` | round6-quests-b*; also F75 |
| Q10542_SearchingForNewPower | 257 | <=20 | audited | `q10542_searching_for_new_power.rs` | round6-quests-b*; also F76-F77 |
| Q10543_SheddingWeight | 167 | <=20 | audited | `q10543_shedding_weight.rs` | round6-quests-b*; also F78 |
| Q10544_SeekerSupplies | 331 | <=20 | audited | `q10544_seeker_supplies.rs` | parity-audit-2026-12-22 §D/§F + parity-checked; round6-quests-b*; also F79 |
| Q10552_ChallengeBalthusKnight | 235 | none (prev. quest) | audited | `q10552_challenge_balthus_knight.rs` | round6-quests-b* |
| Q10553_WhatMattersMoreThanAbility | 285 | none (prev. quest) | audited | `q10553_what_matters_more_than_ability.rs` | round6-quests-b* |
| Q10554_GiftForYou | 314 | none (prev. quest) | audited | `q10554_gift_for_you.rs` | round6-quests-b* |
| Q10555_ChargeAtAntharas | 389 | none (prev. quest) | partial | `q10555_charge_at_antharas.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10556_ForgottenPowerStartOfFate | 715 | none (prev. quest) | audited | `q10556_forgotten_power_start_of_fate.rs` | round6-quests-b* |
| Q10557_NewPowerWindsOfFate | 277 | none (prev. quest) | audited | `q10557_new_power_winds_of_fate.rs` | round6-quests-b* |
| Q10558_HiddenInChaos | 40 | max lvl+ | n/a | — | Java `not_done/` stub: loaded by QuestMasterHandler but only a start NPC and `addCondMinLevel(PLAYER_MAXIMUM_LEVEL)`, no steps; not ported |
| Q10559_BeforeTheGuide | 153 | none (prev. quest) | audited | `q10559_before_the_guide.rs` | round6-quests-b* |
| Q10560_WayOfWanderingKnight | 309 | 85-97 | partial | `q10560_way_of_wandering_knight.rs` | F223 (named fixes only) |
| Q10561_AcrossTheDeathLine | 199 | 85-97 | partial | `q10561_across_the_death_line.rs` | F223 (named fixes only) |
| Q10562_TakeUpArms | 175 | 85-97 | partial | `q10562_take_up_arms.rs` | F223 (named fixes only) |
| Q10563_ControlOfPower | 234 | 85-99 | partial | `herphahs_last_lessons.rs` | F223 (named fixes only) |
| Q10564_ProveProgress | 232 | 85-99 | partial | `herphahs_last_lessons.rs` | F223 (named fixes only) |
| Q10565_NothingIsImpossible | 232 | 85-99 | partial | `herphahs_last_lessons.rs` | F223 (named fixes only) |
| Q10566_BestChoice | 136 | 95+ | partial | `q10566_best_choice.rs` | F224 (named fixes only) |
| Q10567_SpecialMissionNornilsGarden | 231 | 93-96 | partial | `isle_of_souls_missions.rs` | F225 (named fixes only) |
| Q10568_KamaelsTechnologicalAdvancement | 184 | 102+ | partial | `q10568_kamaels_technological_advancement.rs` | F237 (named) (named fixes only); F237 blanket |
| Q10569_DeclarationOfWar | 306 | 102+ | partial | `q10569_declaration_of_war.rs` | F237 (named) (named fixes only); F237 blanket |
| Q10570_HurrahForKamaelsIndependence | 40 | max lvl+ | n/a | — | Java `not_done/` stub: loaded by QuestMasterHandler but only a start NPC and `addCondMinLevel(PLAYER_MAXIMUM_LEVEL)`, no steps; not ported |
| Q10571_StrategicReconciliation | 154 | 95-106 | partial | `q10571_strategic_reconciliation.rs` | F225 (named fixes only) |
| Q10572_ToExpelTheEmbryosForces | 40 | max lvl+ | n/a | — | Java `not_done/` stub: loaded by QuestMasterHandler but only a start NPC and `addCondMinLevel(PLAYER_MAXIMUM_LEVEL)`, no steps; not ported |
| Q10574_SpecialMissionFortuna | 40 | max lvl+ | n/a | — | Java `not_done/` stub: loaded by QuestMasterHandler but only a start NPC and `addCondMinLevel(PLAYER_MAXIMUM_LEVEL)`, no steps; not ported |
| Q10575_LetsGoFishing | 203 | 95+ | partial | `best_choice_missions.rs` | F224 (named fixes only) |
| Q10576_GlitteringWeapons | 232 | 95+ | partial | `best_choice_missions.rs` | F224 (named fixes only) |
| Q10577_TemperARustingBlade | 182 | 95+ | partial | `best_choice_missions.rs` | F224 (named fixes only) |
| Q10578_TheSoulOfASword | 194 | 95+ | partial | `best_choice_missions.rs` | F224 (named fixes only) |
| Q10579_ContainingTheAttributePower | 258 | 95+ | partial | `best_choice_missions.rs` | F224 (named fixes only) |
| Q10580_SpecialMissionDefeatSpezion | 40 | max lvl+ | n/a | — | Java `not_done/` stub: loaded by QuestMasterHandler but only a start NPC and `addCondMinLevel(PLAYER_MAXIMUM_LEVEL)`, no steps; not ported |
| Q10594_FergasonsScheme | 329 | 97+ | partial | `q10594_fergasons_scheme.rs` | F225 (named fixes only) |
| Q10595_TheDimensionalWarpPart8 | 40 | max lvl+ | n/a | — | Java `not_done/` stub: loaded by QuestMasterHandler but only a start NPC and `addCondMinLevel(PLAYER_MAXIMUM_LEVEL)`, no steps; not ported |
| Q10596_TheDimensionalWarpPart9 | 40 | max lvl+ | n/a | — | Java `not_done/` stub: loaded by QuestMasterHandler but only a start NPC and `addCondMinLevel(PLAYER_MAXIMUM_LEVEL)`, no steps; not ported |
| Q10597_EscapeToTheShadowOfTheMotherTree | 280 | 103+ | partial | `q10597_escape_to_the_shadow_of_the_mother_tree.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10598_WithAllYourMight | 224 | 103+ | partial | `q10598_with_all_your_might.rs` | F237 (named) (named fixes only); F237 blanket |
| Q10599_ThreadOfFateHangingOnTheMotherTree | 235 | 103+ | partial | `q10599_thread_of_fate_hanging_on_the_mother_tree.rs` | F237 (named) (named fixes only); F237 blanket |
| Q10658_MakkumInTheDimension | 139 | 100+ | partial | `q10658_makkum_in_the_dimension.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10701_TheRoadToDestruction | 122 | 93+ | partial | `q10701_the_road_to_destruction.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10702_TheRoadToInfinity | 122 | 95+ | partial | `q10702_the_road_to_infinity.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10703_BottleOfIstinasSoul | 137 | 97+ | partial | `q10703_bottle_of_istinas_soul.rs` | F229 (named fixes only) |
| Q10704_BottleOfOctavisSoul | 138 | 95+ | partial | `q10704_bottle_of_octavis_soul.rs` | F228 (named fixes only) |
| Q10705_BottleOfTautisSoul | 134 | 97+ | partial | `q10705_bottle_of_tautis_soul.rs` | F227 (named fixes only) |
| Q10707_FlamesOfSorrow | 187 | 46-51 | partial | `q10707_flames_of_sorrow.rs` | F176, F178 (named fixes only) |
| Q10708_StrengthenTheBarrier | 161 | 52-57 | partial | `q10708_strengthen_the_barrier.rs` | F176, F178 (named fixes only) |
| Q10709_TheStolenSeed | 219 | 56-61 | partial | `q10709_the_stolen_seed.rs` | F176, F178 (named fixes only) |
| Q10710_LifeEnergyRepository | 167 | 61-65 | partial | `q10710_life_energy_repository.rs` | F190 (named fixes only) |
| Q10732_AForeignLand | 128 | <=20 | audited | `q10732_a_foreign_land.rs` | round5-quests-b |
| Q10733_TheTestForSurvival | 162 | <=20 | audited | `q10733_the_test_for_survival.rs` | round6-quests-b*; also F85 |
| Q10734_DoOrDie | 295 | 20+* | audited | `q10734_do_or_die.rs` | round6-quests-b*; also F82, F83, F86 |
| Q10735_ASpecialPower | 175 | 4-20 | audited | `q10735_a_special_power.rs` | round5-quests-b; also F84 |
| Q10736_ASpecialPower | 174 | 4-20 | partial | `q10735_a_special_power.rs` | F84 (named fixes only) |
| Q10737_GrakonsWarehouse | 188 | 5+* | partial | `q10737_grakons_warehouse.rs` | F82 (named fixes only) |
| Q10738_AnInnerBeauty | 130 | 5-20 | audited | `q10738_an_inner_beauty.rs` | round6-quests-b*; also F85 |
| Q10739_SupplyAndDemand | 224 | 6-20 | audited | `q10739_supply_and_demand.rs` | round6-quests-b*; also F85 |
| Q10740_NeverForget | 201 | 8-20 | audited | `q10740_never_forget.rs` | round5-quests-b |
| Q10741_ADraughtForTheCold | 179 | 10-20 | audited | `q10741_a_draught_for_the_cold.rs` | round6-quests-b*; also F85 |
| Q10742_AFurryFriend | 236 | 11-20 | audited | `q10742_a_furry_friend.rs` | round6-quests-b*; also F89 |
| Q10743_StrangeFungus | 215 | 13-20 | audited | `q10743_strange_fungus.rs` | round5-quests-b |
| Q10744_StrongerThanSteel | 168 | 15-20 | audited | `q10744_stronger_than_steel.rs` | round5-quests-b |
| Q10745_TheSecretIngredients | 194 | 17-25 | audited | `q10745_the_secret_ingredients.rs` | round6-quests-b*; also F87-F88 |
| Q10746_SeeTheWorld | 168 | 19-25 | audited | `q10746_see_the_world.rs` | round5-quests-b |
| Q10748_MysteriousSuggestion1 | 197 | 85+ | partial | `q10748_mysterious_suggestion_1.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10749_MysteriousSuggestion2 | 198 | 85+ | partial | `q10749_mysterious_suggestion_2.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10751_WindsOfFateEncounters | 582 | 38+ | audited | `q10751_winds_of_fate_encounters.rs` | parity-audit-2026-12-22 §D/§F + parity-checked; round6-quests-b* |
| Q10752_WindsOfFateAPromise | 607 | 76+* | audited | `q10752_winds_of_fate_a_promise.rs` | parity-audit-2026-12-22 §D/§F + parity-checked |
| Q10753_WindsOfFateChoices | 887 | 85+* | audited | `q10753_winds_of_fate_choices.rs` | parity-audit-2026-12-22 §D/§F + parity-checked; also F176 |
| Q10755_LettersFromTheQueenWindyHill | 131 | 20+* | audited | `q10755_letters_from_the_queen_windy_hill.rs` | round5-quests-b |
| Q10756_AnInterdimensionalDraft | 146 | 20+ | audited | `q10756_an_interdimensional_draft.rs` | round5-quests-b |
| Q10757_QuietingTheStorm | 187 | 24+ | audited | `q10757_quieting_the_storm.rs` | round5-quests-b |
| Q10758_TheOathOfTheWind | 154 | 28+ | audited | `q10758_the_oath_of_the_wind.rs` | round6-quests-b*; also F167 |
| Q10760_LettersFromTheQueenOrcBarracks | 131 | 30+* | audited | `q10760_letters_from_the_queen_orc_barracks.rs` | round5-quests-b |
| Q10761_AnOrcInLove | 175 | 30+ | audited | `q10761_an_orc_in_love.rs` | round5-quests-b |
| Q10762_MarionetteSpirit | 137 | 34+ | audited | `q10762_marionette_spirit.rs` | round5-quests-b |
| Q10763_TerrifyingChertuba | 136 | 34+ | audited | `q10763_terrifying_chertuba.rs` | round5-quests-b |
| Q10764_FreeSpirit | 171 | 38+ | audited | `q10764_free_spirit.rs` | round5-quests-b |
| Q10766_ANewCraft | 239 | 85+ | partial | `q10766_a_new_craft.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10767_AWholeNewLevelOfAlchemy | 164 | 97+ | partial | `q10767_a_whole_new_level_of_alchemy.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10769_LettersFromTheQueenCrumaTowerPart1 | 139 | 40+* | audited | `q10769_letters_from_the_queen_cruma_tower_part1.rs` | round5-quests-b |
| Q10770_InSearchOfTheGrail | 173 | 40+ | audited | `q10770_in_search_of_the_grail.rs` | round5-quests-b |
| Q10771_VolatilePower | 226 | 44+ | partial | `q10771_volatile_power.rs` | F173 (named fixes only) |
| Q10772_ReportsFromCrumaTowerPart1 | 176 | 45+ | audited | `q10772_reports_from_cruma_tower_part1.rs` | round5-quests-b |
| Q10774_LettersFromTheQueenCrumaTowerPart2 | 135 | 46+* | ported, not audited | `q10774_letters_from_the_queen_cruma_tower_part2.rs` | ported from Java in S12 batches |
| Q10775_InSearchOfAnAncientGiant | 164 | 46+ | ported, not audited | `q10775_in_search_of_an_ancient_giant.rs` | ported from Java in S12 batches |
| Q10776_TheWrathOfTheGiants | 304 | 46+ | partial | `q10776_the_wrath_of_the_giants.rs` | F174, F176 (named fixes only) |
| Q10777_ReportsFromCrumaTowerPart2 | 178 | 46+ | ported, not audited | `q10777_reports_from_cruma_tower_part2.rs` | ported from Java in S12 batches |
| Q10779_LettersFromTheQueenSeaOfSpores | 134 | 52+* | ported, not audited | `q10779_letters_from_the_queen_sea_of_spores.rs` | ported from Java in S12 batches |
| Q10780_AWeakenedBarrier | 181 | 52-58 | partial | `q10780_a_weakened_barrier.rs` | F176 (named fixes only) |
| Q10781_IngredientsToEnforcements | 154 | 52-58 | partial | `q10781_ingredients_to_enforcements.rs` | F176 (named fixes only) |
| Q10782_LettersFromTheQueenForsakenPlains | 133 | 56+* | ported, not audited | `q10782_letters_from_the_queen_forsaken_plains.rs` | ported from Java in S12 batches |
| Q10783_TracesOfAnAmbush | 178 | 56-61 | partial | `q10783_traces_of_an_ambush.rs` | F176, F179 (named fixes only) |
| Q10784_TheBrokenDevice | 161 | 56-61 | partial | `q10784_the_broken_device.rs` | F176 (named fixes only) |
| Q10785_LettersFromTheQueenFieldsOfMassacre | 133 | 61+* | ported, not audited | `q10785_letters_from_the_queen_fields_of_massacre.rs` | ported from Java in S12 batches |
| Q10786_ResidentProblemSolver | 184 | 61-65 | ported, not audited | `q10786_resident_problem_solver.rs` | ported from Java in S12 batches |
| Q10787_ASpyMission | 172 | 61-65 | partial | `q10787_a_spy_mission.rs` | F191 (named fixes only) |
| Q10789_LettersFromTheQueenSwampOfScreams | 139 | 65+* | ported, not audited | `q10789_letters_from_the_queen_swamp_of_screams.rs` | ported from Java in S12 batches |
| Q10790_AMercenaryHelper | 181 | 65-70 | partial | `q10790_a_mercenary_helper.rs` | F194 (named fixes only) |
| Q10791_TheManOfMystery | 229 | 65-70 | partial | `q10791_the_man_of_mystery.rs` | F194 (named fixes only) |
| Q10792_LettersFromTheQueenForestOfTheDead | 140 | 65+* | partial | `q10792_letters_from_the_queen_forest_of_the_dead.rs` | F194 (named fixes only) |
| Q10793_SaveTheSouls | 182 | 65-70 | ported, not audited | `q10793_save_the_souls.rs` | ported from Java in S12 batches |
| Q10794_InvestigateTheForest | 235 | 65-70 | partial | `q10794_investigate_the_forest.rs` | F194 (named fixes only) |
| Q10795_LettersFromTheQueenWallOfAgros | 134 | 70+* | ported, not audited | `q10795_letters_from_the_queen_wall_of_agros.rs` | ported from Java in S12 batches |
| Q10796_TheEyeThatDefiedTheGods | 199 | 70-75 | ported, not audited | `q10796_the_eye_that_defied_the_gods.rs` | ported from Java in S12 batches |
| Q10797_CrossingFate | 191 | 70-75 | ported, not audited | `q10797_crossing_fate.rs` | ported from Java in S12 batches |
| Q10798_LettersFromTheQueenDragonValley | 134 | 81+* | ported, not audited | `q10798_letters_from_the_queen_dragon_valley.rs` | ported from Java in S12 batches |
| Q10799_StrangeThingsAfootInTheValley | 181 | 81-84 | partial | `q10799_strange_things_afoot_in_the_valley.rs` | F204 (named fixes only) |
| Q10800_ReconnaissanceAtDragonValley | 183 | 76-85 | partial | `q10800_reconnaissance_at_dragon_valley.rs` | F204 (named fixes only) |
| Q10801_TheDimensionalWarpPart1 | 187 | 99+ | partial | `q10801_the_dimensional_warp_part_1.rs` | F250 (named fixes only); F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10802_TheDimensionalWarpPart2 | 187 | 99+ | partial | `q10802_the_dimensional_warp_part_2.rs` | F250 (named fixes only); F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10803_TheDimensionalWarpPart3 | 189 | 99+ | partial | `q10803_the_dimensional_warp_part_3.rs` | F250 (named fixes only); F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10804_TheDimensionalWarpPart4 | 189 | 99+ | partial | `q10804_the_dimensional_warp_part_4.rs` | F250 (named fixes only); F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10805_TheDimensionalWarpPart5 | 189 | 99+ | partial | `q10805_the_dimensional_warp_part_5.rs` | F250 (named fixes only); F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10806_TheDimensionalWarpPart6 | 187 | 99+ | partial | `q10806_the_dimensional_warp_part_6.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10807_TheDimensionalWarpPart7 | 187 | 99+ | partial | `q10807_the_dimensional_warp_part_7.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10811_ExaltedOneWhoFacesTheLimit | 156 | 99+* | partial | `q10811_exalted_one_who_faces_the_limit.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10812_FacingSadness | 245 | 99+ | partial | `q10812_facing_sadness.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10813_ForGlory | 181 | 99+ | partial | `q10813_for_glory.rs` | F259 (named fixes only); F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10814_BefittingOfTheStatus | 323 | 99+ | partial | `q10814_befitting_of_the_status.rs` | F237 (named) (named fixes only); F237 blanket |
| Q10815_StepUp | 214 | 99+ | partial | `q10815_step_up.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10817_ExaltedOneWhoOvercomesTheLimit | 144 | 99+ | partial | `q10817_exalted_one_who_overcomes_the_limit.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10818_ConfrontingAGiantMonster | 196 | 99+ | partial | `q10818_confronting_a_giant_monster.rs` | F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10819_ForHonor | 192 | 99+ | partial | `q10819_for_honor.rs` | F259 (named fixes only); F237 blanket (step/pay buttons, party kill credit, unset steps; robot-finished) |
| Q10820_RelationshipsBefittingOfTheStatus | 190 | 99+ | audited | `q10820_relationships_befitting_of_the_status.rs` | round6-quests-d* |
| Q10821_HelpingOthers | 153 | 99+ | audited | `q10821_helping_others.rs` | round6-quests-d* |
| Q10823_ExaltedOneWhoShattersTheLimit | 153 | 100+ | audited | `q10823_exalted_one_who_shatters_the_limit.rs` | round6-quests-d* |
| Q10824_ConfrontingTheGreatestDanger | 155 | 100+ | audited | `q10824_confronting_the_greatest_danger.rs` | round6-quests-d* |
| Q10825_ForVictory | 178 | 100+ | partial | `q10825_for_victory.rs` | F237 (named) (named fixes only); F237 blanket |
| Q10826_LuckBefittingOfTheStatus | 204 | 100+ | partial | `q10826_luck_befitting_of_the_status.rs` | F237 (named) (named fixes only); F237 blanket |
| Q10827_StepUpToLead | 209 | 100+ | partial | `q10827_step_up_to_lead.rs` | F237 (named) (named fixes only); F237 blanket |
| Q10829_InSearchOfTheCause | 189 | 100+ | audited | `q10829_in_search_of_the_cause.rs` | round6-quests-d* |
| Q10830_TheLostGardenOfSpirits | 152 | 100+ | audited | `q10830_the_lost_garden_of_spirits.rs` | round6-quests-d* |
| Q10831_UnbelievableSight | 183 | 100+ | audited | `q10831_unbelievable_sight.rs` | round6-quests-d* |
| Q10832_EnergyOfSadnessAndAnger | 234 | 102+ | audited | `q10832_energy_of_sadness_and_anger.rs` | round6-quests-d* |
| Q10833_PutTheQueenOfSpiritsToSleep | 147 | 102+ | audited | `q10833_put_the_queen_of_spirits_to_sleep.rs` | round6-quests-d* |
| Q10836_DisappearedClanMember | 155 | 101+ | partial | `q10836_disappeared_clan_member.rs` | F237 (named) (named fixes only); F237 blanket |
| Q10837_LookingForTheBlackbirdClanMember | 213 | 101+ | audited | `q10837_looking_for_the_blackbird_clan_member.rs` | round6-quests-d* |
| Q10838_TheReasonForNotBeingAbleToGetOut | 191 | 101+ | audited | `q10838_the_reason_for_not_being_able_to_get_out.rs` | round6-quests-d* |
| Q10839_BlackbirdsNameValue | 183 | 101+ | audited | `q10839_blackbirds_name_value.rs` | round6-quests-d* |
| Q10840_TimeToRecover | 184 | 101+ | audited | `q10840_time_to_recover.rs` | round6-quests-d* |
| Q10841_DeepInsideAteliaFortress | 170 | 101+ | audited | `q10841_deep_inside_atelia_fortress.rs` | round6-quests-d* |
| Q10843_AnomalyInTheEnchantedValley | 143 | 100+ | audited | `q10843_anomaly_in_the_enchanted_valley.rs` | round6-quests-d* |
| Q10844_BloodyBattleSeizingSupplies | 205 | 101+ | audited | `q10844_bloody_battle_seizing_supplies.rs` | round6-quests-d* |
| Q10845_BloodyBattleRescueTheSmiths | 290 | 101+ | partial | `q10845_bloody_battle_rescue_the_smiths.rs` | F237 (named) (named fixes only); F237 blanket |
| Q10846_BloodyBattleMeetingTheCommander | 169 | 101+ | audited | `q10846_bloody_battle_meeting_the_commander.rs` | round6-quests-d* |
| Q10848_TrialsBeforeTheBattle | 265 | 99+ | audited | `q10848_trials_before_the_battle.rs` | round6-quests-d* |
| Q10849_TrialsForAdaptation | 309 | 102+ | audited | `q10849_trials_for_adaptation.rs` | round6-quests-d* |
| Q10851_ElvenBotany | 205 | 102+ | audited | `q10851_elven_botany.rs` | round6-quests-d* |
| Q10852_TheMotherTreeRevivalProject | 260 | 102+ | audited | `q10852_the_mother_tree_revival_project.rs` | round6-quests-d* |
| Q10853_ToWeakenTheGiants | 287 | 100+ | partial | `q10853_to_weaken_the_giants.rs` | F237 (named) (named fixes only); F237 blanket |
| Q10854_ToSeizeTheFortress | 425 | 101+ | partial | `q10854_to_seize_the_fortress.rs` | F237 (named) (named fixes only); F237 blanket |
| Q10856_SuperionAppears | 181 | 102+ | audited | `q10856_superion_appears.rs` | round6-quests-d* |
| Q10857_SecretTeleport | 202 | 102+ | audited | `q10857_secret_teleport.rs` | round6-quests-d* |
| Q10858_QueenRamonaControllerOfTheVessel | 150 | 102+ | audited | `q10858_queen_ramona_controller_of_the_vessel.rs` | round6-quests-d* |
| Q10859_OwnTheEarthAndTheHeavens | 150 | 102+ | audited | `q10859_own_the_earth_and_the_heavens.rs` | round6-quests-d* |
| Q10873_ExaltedReachingAnotherLevel | 143 | 103+ | partial | `q10873_exalted_reaching_another_level.rs` | F237 (named) (named fixes only); F237 blanket |
| Q10874_AgainstTheNewEnemy | 283 | 103+ | audited | `q10874_against_the_new_enemy.rs` | round6-quests-d* |
| Q10875_ForReputation | 178 | 103+ | partial | `q10875_for_reputation.rs` | F237 (named) (named fixes only); F237 blanket |
| Q10876_LeadersGrace | 164 | 103+ | partial | `q10876_leaders_grace.rs` | F237 (named) (named fixes only); F237 blanket |
| Q10877_BreakThroughCrisis | 191 | 103+ | audited | `q10877_break_through_crisis.rs` | round6-quests-d* |
| Q10879_ExaltedGuideToPower | 143 | 105+ | audited | `q10879_exalted_guide_to_power.rs` | round6-quests-d* |
| Q10880_TheLastOneStanding | 318 | 104+ | audited | `q10880_the_last_one_standing.rs` | round6-quests-d* |
| Q10881_ForThePride | 189 | 104+ | audited | `q10881_for_the_pride.rs` | round6-quests-d* |
| Q10882_VictoryCollection | 207 | 104+ | partial | `q10882_victory_collection.rs` | F237 (named) (named fixes only); F237 blanket |
| Q10883_ImmortalHonor | 186 | 104+ | partial | `q10883_immortal_honor.rs` | F237 (named) (named fixes only); F237 blanket |

## Suggested next audits

Twelve batches cover every quest still partial or not audited (353). Families and chains stay together; shared port files are read once per batch. The order puts first the batches that raise coverage most (a not-audited quest counts 1, a partial one ½) and that sit where players spend the most time; the cumulative figures assume round 6 is merged. **Coverage passes 90 % of quests after batch 9 and 90 % of lines after batch 8.** Gain = quest points added (N full + P half).

### Batch 1: Kekropus' letters, 40–76, plus the Ertheia newbie leftovers

30 quests (21 not audited, 9 partial), 5,145 Java lines; gain 25.5 quests / 4,304 lines; cumulative **67.3 %** of quests, **70.0 %** of lines.

10390, 10397†, 10398, 10399, 10401†, 10402, 10403, 10404†, 10405†, 10406†, 10408†, 10409†, 10410†, 10411†, 10412†, 10413†, 10414†, 10415†, 10416†, 10417, 10419†, 10420†, 10421†, 10422†, 10424†, 10425†, 10426†, 10427, 10736, 10737

The letter quests run on `letter_quest.rs`, already audited in round 5; the per-quest parts (pages, rewards, the follow-up hunts) are what is left. 10736 shares `q10735_a_special_power.rs` with the audited 10735.

### Batch 2: Levels 76–84: Navari's Varka/Ketra letters, Dragon Valley (10452), mid-level dailies

31 quests (16 not audited, 15 partial), 5,809 Java lines; gain 23.5 quests / 4,266 lines; cumulative **71.5 %** of quests, **73.3 %** of lines.

10521†, 10522†, 10523†, 10524†, 10525†, 10526†, 10527, 10528†, 10530†, 10531, 10532, 10534†, 10452, 764, 765, 10370, 10371, 10372, 491, 61, 901, 10501†, 10502†, 10503†, 10273, 10274†, 476†, 485†, 488, 489†, 119

Navari's Varka/Ketra letters mirror the Kekropus line; Dragon Valley 10530–10534 and 10452 share monsters; the 476/485/488/489 dailies are one shape.

### Batch 3: Ertheia: Queen Navari's letters and the Seal line, 44–85

30 quests (13 not audited, 17 partial), 5,299 Java lines; gain 21.5 quests / 3,670 lines; cumulative **75.4 %** of quests, **76.1 %** of lines.

10707, 10708, 10709, 10710, 10771, 10774†, 10775†, 10776, 10777†, 10779†, 10780, 10781, 10782†, 10783, 10784, 10785†, 10786†, 10787, 10789†, 10790, 10791, 10792, 10793†, 10794, 10795†, 10796†, 10797†, 10798†, 10799, 10800

The Ertheia continuation of rounds 5/6 (10755–10772). 10707–10710 and 10780/10781/10783/10784 had only start buttons gated (F176/F178).

### Batch 4: Seven Signs, Rafforty's line to Freya, Beast Farm, 79–84

30 quests (2 not audited, 28 partial), 9,549 Java lines; gain 16 quests / 4,944 lines; cumulative **78.3 %** of quests, **79.9 %** of lines.

192, 193, 194, 196, 197, 198, 10292, 10293, 10294, 10295, 10296, 10283, 10284, 10285, 10286, 10287, 10288†, 10289, 237, 238, 239, 240†, 254, 278, 452, 454, 455, 457, 464, 10418

Large scripts with step-heavy talks and instances (192–198, 10292–10296 with the Library and Monastery, 10283–10289 with Jinia's hideouts and Freya).

### Batch 5: Levels 40–64 classic chains: Temple/Shadow Fox, Nikola 183–191, Ice Merchant, outlaw hunts

29 quests (0 not audited, 29 partial), 8,568 Java lines; gain 14.5 quests / 4,284 lines; cumulative **80.9 %** of quests, **83.2 %** of lines.

134, 135, 136, 138, 139, 140, 141, 183, 184, 185, 186, 187, 188, 189, 190, 191, 115, 648, 371, 386, 482, 483, 10353, 744, 745, 747, 748, 762, 763

All partial through F-entries from porting; the Nikola chain (183–191) has only its start buttons and alarm compared.

### Batch 6: Penny's missions and the area dailies, 85–103

31 quests (2 not audited, 29 partial), 6,459 Java lines; gain 16.5 quests / 3,482 lines; cumulative **83.8 %** of quests, **85.9 %** of lines.

561, 562, 563, 564, 565, 566, 567, 568, 569, 570, 571, 572, 573, 574, 576, 580, 581, 582, 583, 584, 585, 586, 587†, 588, 494, 497, 499, 773†, 774, 752, 753

Most share `altar_and_fairy_missions.rs`, `isle_of_souls_missions.rs`, `kartia_missions.rs`, `special_boss_missions.rs`, `swampland_dailies.rs`, `fairy_settlement_dailies.rs`, `isle_of_souls_dailies.rs`, `kartia_incarnations.rs`.

### Batch 7: Hunters' Guild, Garden of Genesis, Orbis/Spezion story, 85–95

30 quests (3 not audited, 27 partial), 6,202 Java lines; gain 16.5 quests / 3,368 lines; cumulative **86.8 %** of quests, **88.5 %** of lines.

665, 666, 667, 668, 669, 670, 671, 672, 673, 10301, 10302, 10303, 10304, 10305, 10306, 10307, 10310, 10311†, 10312, 10315, 10316, 10317, 10318, 465, 466, 468, 469, 749, 462†, 493†

`hunter_guild_hunts.rs` (666, 668–673) and `garden_of_genesis_dailies.rs` (468, 469) are shared.

### Batch 8: Seeds, Guillotine Fortress, Tauti, the soul bottles, 80–98

31 quests (2 not audited, 29 partial), 5,548 Java lines; gain 16.5 quests / 2,989 lines; cumulative **89.8 %** of quests, **90.8 %** of lines.

10373, 10374, 10375, 10376, 10377, 10378, 10379, 10380, 10381, 10382, 10383, 10384, 10386†, 10387, 10388, 10389, 751, 754, 755, 756, 759, 777, 779, 782†, 10351, 10354, 10703, 10704, 10705, 149, 150

Paired with the instance scripts already touched by F222/F226–F229 (Guillotine Fortress, Seed of Hellfire, Tauti, Istina, Octavis).

### Batch 9: Exalted road and Atelia/Kamael story, 99–106

31 quests (0 not audited, 31 partial), 6,704 Java lines; gain 15.5 quests / 3,352 lines; cumulative **92.5 %** of quests, **93.3 %** of lines.

10811, 10812, 10813, 10814, 10815, 10817, 10818, 10819, 10825, 10826, 10827, 10873, 10875, 10876, 10882, 10883, 10836, 10845, 10853, 10854, 10537, 10538, 10539, 10540, 10568, 10569, 10597, 10598, 10599, 180, 181

F237 named most of these as broken in Java (10539, 10568, 10569, 10598, 10599, 10825–10827, 10836, 10845, 10853, 10854, 10873, 10875, 10876, 10882, 10883); the port's fixes are the thing to re-read.

### Batch 10: Mixed leftovers 60–99: Hot Springs chain, Pailakas, dragons' callings, Olympiad, fortress/castle dungeons, Mystic Tavern

27 quests (3 not audited, 24 partial), 5,635 Java lines; gain 15 quests / 3,048 lines; cumulative **95.2 %** of quests, **95.7 %** of lines.

15†, 16, 17, 19, 618, 627, 663, 129, 144, 146†, 310†, 551, 645, 902, 905, 492, 10504, 10505, 10290, 10291, 511, 512, 726, 727, 789, 833, 835

Small mixed families; 511/512/726/727 go with the fortress and castle dungeons (F245/F260), 833/835 with the Mystic Tavern instance.

### Batch 11: Balthus Knights, Herphah, Best Choice, Blacksmith's Soul, 85–99

27 quests (0 not audited, 27 partial), 6,665 Java lines; gain 13.5 quests / 3,332 lines; cumulative **97.7 %** of quests, **98.2 %** of lines.

10555, 10560, 10561, 10562, 10563, 10564, 10565, 10566, 10567, 10571, 10575, 10576, 10577, 10578, 10579, 10594, 10748, 10749, 10766, 10767, 10355, 10356, 10535, 10701, 10702, 10282, 10385

`herphahs_last_lessons.rs` (10563–10565) and `best_choice_missions.rs` (10575–10579) are shared.

### Batch 12: Dimensional Warp, Annihilated Plains, Embryo, Teredor, 85–106

26 quests (0 not audited, 26 partial), 4,583 Java lines; gain 13 quests / 2,292 lines; cumulative **100.0 %** of quests, **100.0 %** of lines.

459, 460, 10801, 10802, 10803, 10804, 10805, 10806, 10807, 10423, 10442, 10443, 10444, 10445, 10446, 10447, 10450, 10453, 10454, 10455, 10456, 10457, 10459, 10529, 10658, 10297

Top-level content with little traffic; the Dimensional Warp floors go with `F250`'s instance.

† = not audited at all; the others are partial.
