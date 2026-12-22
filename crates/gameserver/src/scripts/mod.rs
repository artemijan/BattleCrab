//! The compiled-in scripts — the Rust counterpart of
//! `dist/game/data/scripts/**.java` (which Java compiles at boot; here each
//! script is a module registering a `QuestScript` trait object in
//! [`build_registry`]). Framework in `game_loop/quests.rs`; this module is
//! only the content.

/// The 60 village masters that the clan and alliance dialogs both attach to —
/// Java's identical `NPCS` array in `ClanMaster` and `AllianceMaster`.
///
/// One list, because it is one fact: these are *the village masters*. Both
/// scripts serve every one of them from a single page set numbered against a
/// virtual npc id (`9000-NN` / `9001-NN`), so a master present in one list and
/// absent from the other would answer one dialog and silently ignore the other.
pub(crate) const VILLAGE_MASTERS: [i32; 60] = [
    30026, 30031, 30037, 30066, 30070, 30109, 30115, 30120, 30154, 30174, //
    30175, 30176, 30187, 30191, 30195, 30288, 30289, 30290, 30297, 30358, //
    30373, 30462, 30474, 30498, 30499, 30500, 30503, 30504, 30505, 30508, //
    30511, 30512, 30513, 30520, 30525, 30565, 30594, 30595, 30676, 30677, //
    30681, 30685, 30687, 30689, 30694, 30699, 30704, 30845, 30847, 30849, //
    30854, 30857, 30862, 30865, 30894, 30897, 30900, 30905, 30910, 30913,
];
mod aden_reconstructor_manager;
mod advent_of_delusion;
pub(crate) mod adventure_guildsman;
pub mod adventurers_guide;
mod air_ship_controller;
mod air_ship_gludio_gracia;
pub mod alchemist_manager;
mod alexandria;
pub mod alliance_master;
pub mod altar_and_fairy_missions;
mod altar_of_shilen;
mod anais;
pub(crate) mod anakim_and_lilith;
pub mod antharas_heart;
mod antharas_nest;
pub mod apherus;
pub(crate) mod arcan_city;
mod area_monsters;
mod area_npcs;
pub(crate) mod area_scenes;
mod ashen_shadow_revolutionaries;
pub(crate) mod atelia_manager;
pub mod avant_garde;
pub mod awakening_master;
pub mod baby_pets;
pub mod baium;
mod balok_warzone;
mod balthus_npcs;
mod balthus_powers;
mod baylor_warzone;
mod beast_farm;
mod belas;
pub(crate) mod beleth;
pub mod best_choice_missions;
pub mod black_judge;
mod black_marketeer_of_mammon;
pub mod castle_chamberlain;
mod castle_dungeon;
mod castle_services;
pub mod cavern_of_the_pirate_captain;
mod celestiel;
mod cerenas;
pub mod chamber_of_delusion;
mod chamber_of_prophecies;
pub mod clan_hall_auctioneer;
pub mod clan_hall_door_manager;
pub mod clan_hall_manager;
pub mod clan_master;
mod clan_trader;
mod class_transfer_talk;
mod combat_npcs;
mod command_post;
mod cruma_alarm;
pub mod crystal_caverns;
mod crystal_caverns_coral_garden;
mod crystal_caverns_emerald_square;
mod crystal_caverns_steam_corridor;
pub mod dark_cloud_mansion;
mod dark_water_dragon;
mod delusion_teleport;
mod den_of_evil;
mod dimension_makkum;
pub mod dimensional_merchant;
mod dimensional_wrap;
mod dinford;
mod elroki_teleporters;
pub(crate) mod enchanted_megaliths;
pub mod endrigos_hunts;
pub(crate) mod energy_seeds;
mod evas_hidden_space;
mod evil_incubator;
pub mod faeron_training_grounds;
pub mod fairy_settlement_dailies;
mod fame_manager;
pub(crate) mod fantasy_isle;
mod fioren;
mod forge_of_the_gods;
mod fortress_dungeon;
mod fortress_of_the_dead;
pub(crate) mod fortress_services;
mod fortuna;
pub mod four_sepulchers;
pub mod freya_jinia;
pub mod freya_sirra;
pub mod freyas_steward;
mod frozen_labyrinth;
pub mod garden_of_genesis_dailies;
pub mod guillotine_fortress;
mod handys_block_checker;
pub mod hardin;
pub(crate) mod harnak_ruins;
mod harnak_underground_ruins;
mod hatchling_nests;
pub mod healer_trainer;
pub(crate) mod helios;
mod hermuncus_minion;
pub mod herphahs_last_lessons;
mod hot_springs;
pub mod hunter_guild_hunts;
pub mod ice_queens_castle;
pub mod ice_queens_castle_battle;
pub mod isle_of_souls_dailies;
pub mod isle_of_souls_missions;
mod istina_cavern;
pub mod jinia_guild_hideout;
mod kamaloka;
mod karaphon_habitat;
pub mod kartia_helpers;
pub mod kartia_incarnations;
pub mod kartia_missions;
pub mod kartias_labyrinth;
pub(crate) mod kelbim;
pub mod kimerian;
pub(crate) mod krateis_cube;
mod la_vie_en_rose;
pub mod labyrinth_of_belis;
pub mod large_cocoon;
pub mod last_imperial_tomb;
mod lekon;
mod letter_quest;
mod limit_barrier;
pub(crate) mod lindvior;
mod mammons;
mod manor_manager;
mod memory_of_disaster;
pub mod mentor_guide;
mod merlot;
mod messiah_outer;
mod minigame;
mod misc_npcs;
pub mod mithril_mine;
mod mob_behaviours;
pub mod monk_of_chaos;
pub mod monument_of_heroes;
pub mod museum_dungeon;
mod mysterious_wizard;
mod mystic_tavern;
mod name_change_ticket;
pub(crate) mod nerva_prison;
pub mod nightmare_kamaloka;
mod nikola_contract;
pub mod nobless_master;
mod nornil_teleport_device;
mod nornils_garden;
mod nottingale;
mod npc_buffers;
pub(crate) mod nursery;
mod octavis_warzone;
pub mod oly_buffer;
mod oly_manager;
mod orc_outposts;
mod pagan_keys;
mod pagan_teleporters;
pub(crate) mod pailaka_devils_legacy;
pub(crate) mod pailaka_injured_dragon;
pub(crate) mod pailaka_rune_castle;
pub(crate) mod pailaka_song_of_ice_and_fire;
pub mod pantheon;
mod plains_of_dion;
pub mod primeval_isle;
pub mod prison_of_darkness;
mod proclaimer;
mod proof_of_courage;
pub(crate) mod provisional_halls;
pub mod q00013_parcel_delivery;
pub mod q00015_sweet_whispers;
pub mod q00016_the_coming_darkness;
pub mod q00017_light_and_darkness;
pub mod q00019_go_to_the_pastureland;
pub mod q00020_bring_up_with_love;
pub mod q00031_secret_buried_in_the_swamp;
pub mod q00032_an_obvious_lie;
pub mod q00033_make_a_pair_of_dress_shoes;
pub mod q00034_in_search_of_cloth;
pub mod q00035_find_glittering_jewelry;
pub mod q00036_make_a_sewing_kit;
pub mod q00037_make_formal_wear;
mod q00040_a_special_order;
pub mod q00042_help_the_uncle;
pub mod q00043_help_the_sister;
pub mod q00044_help_the_son;
pub mod q00061_law_enforcement;
pub mod q00109_in_search_of_the_nest;
pub mod q00110_to_the_primeval_isle;
pub mod q00111_elrokian_hunters_proof;
pub mod q00115_the_other_side_of_truth;
pub mod q00119_last_imperial_prince;
pub mod q00124_meeting_the_elroki;
pub mod q00125_the_name_of_evil_1;
pub mod q00126_the_name_of_evil_2;
mod q00128_pailaka_song_of_ice_and_fire;
mod q00129_pailaka_devils_legacy;
pub mod q00134_temple_missionary;
pub mod q00135_temple_executor;
pub mod q00136_more_than_meets_the_eye;
pub mod q00137_temple_champion_part1;
pub mod q00138_temple_champion_part2;
pub mod q00139_shadow_fox_part1;
pub mod q00140_shadow_fox_part2;
pub mod q00141_shadow_fox_part3;
mod q00142_fallen_angel_request_of_dawn;
mod q00143_fallen_angel_request_of_dusk;
mod q00144_pailaka_injured_dragon;
pub mod q00146_the_zero_hour;
mod q00149_primal_mother_istina;
mod q00150_extreme_challenge_primal_mother_resurrected;
mod q00177_split_destiny;
mod q00180_infernal_flames_burning_in_crystal_prison;
mod q00181_devils_strike_back_advent_of_balok;
pub mod q00183_relic_exploration;
pub mod q00184_art_of_persuasion;
pub mod q00185_nikolas_cooperation;
pub mod q00186_contract_execution;
pub mod q00187_nikolas_heart;
pub mod q00188_seal_removal;
pub mod q00189_contract_completion;
pub mod q00190_lost_dream;
pub mod q00191_vain_conclusion;
pub mod q00192_seven_signs_series_of_doubt;
pub mod q00193_seven_signs_dying_message;
pub mod q00194_seven_signs_mammons_contract;
pub mod q00195_seven_signs_secret_ritual_of_the_priests;
pub mod q00196_seven_signs_seal_of_the_emperor;
pub mod q00197_seven_signs_the_sacred_book_of_seal;
pub mod q00198_seven_signs_embryo;
pub mod q00210_obtain_a_wolf_pet;
pub mod q00237_winds_of_change;
pub mod q00238_success_failure_of_business;
pub mod q00239_wont_you_join_us;
pub mod q00240_im_the_only_one_you_can_trust;
pub mod q00254_legendary_tales;
pub mod q00270_the_one_who_ends_silence;
pub mod q00278_home_security;
pub mod q00310_only_what_remains;
mod q00337_audience_with_the_land_dragon;
pub mod q00344_1000_years_the_end_of_lamentation;
pub mod q00371_shrieks_of_ghosts;
pub mod q00386_stolen_dignity;
pub mod q00420_little_wing;
pub mod q00421_little_wings_big_adventure;
pub mod q00450_grave_robber_rescue;
pub mod q00451_luciens_altar;
pub mod q00452_finding_the_lost_soldiers;
mod q00453_not_strong_enough_alone;
pub mod q00454_completely_lost;
pub mod q00455_wings_of_sand;
mod q00456_dont_know_dont_care;
pub mod q00457_lost_and_found;
mod q00458_perfect_form;
mod q00459_the_villain_of_the_underground_mine_teredor;
mod q00460_precious_research_material;
pub mod q00462_stuffed_ancient_heroes;
pub mod q00464_oath;
pub mod q00465_we_are_friends;
pub mod q00466_placing_my_small_power;
pub mod q00470_divinity_protector;
mod q00471_breaking_through_the_emerald_square;
mod q00472_challenge_steam_corridor;
mod q00473_in_the_coral_garden;
pub mod q00474_waiting_for_the_summer;
pub mod q00476_plain_mission;
pub mod q00482_recertification_of_value;
pub mod q00483_intended_tactic;
pub mod q00485_hot_spring_water;
pub mod q00488_wonders_of_caring;
pub mod q00489_in_this_quiet_place;
pub mod q00491_in_nomine_patris;
pub mod q00492_tomb_raiders;
mod q00500_brothers_bound_in_chains;
mod q00511_awl_under_foot;
mod q00512_blade_under_foot;
pub mod q00551_olympiad_starter;
pub mod q00553_olympiad_undefeated;
pub mod q00561_basic_mission_harnak_underground_ruins;
pub mod q00563_basic_mission_bloody_swampland;
pub mod q00580_beyond_the_memories;
pub mod q00617_gather_the_flames;
pub mod q00618_into_the_flame;
pub mod q00620_four_goblets;
pub mod q00621_egg_delivery;
pub mod q00622_specialty_liquor_delivery;
pub mod q00623_the_finest_food;
pub mod q00627_heart_in_search_of_power;
pub mod q00631_delicious_top_choice_meat;
pub mod q00641_attack_sailren;
pub mod q00642_a_powerful_primeval_creature;
pub mod q00643_rise_and_fall_of_the_elroki_tribe;
pub mod q00645_ghosts_of_batur;
pub mod q00648_an_ice_merchants_dream;
pub mod q00662_a_game_of_cards;
pub mod q00663_seductive_whispers;
pub mod q00665_basic_training_for_hunter_guild_member;
pub mod q00667_how_to_cover_shilens_eyes;
mod q00674_changes_in_the_shadow_of_the_mother_tree;
mod q00675_what_the_thread_of_the_past_shows;
pub mod q00688_defeat_the_elrokian_raiders;
mod q00726_light_within_the_darkness;
mod q00727_hope_within_the_darkness;
mod q00737_a_sword_hidden_in_a_smile;
mod q00738_dimensional_exploration_of_the_unworldly_visitors;
mod q00743_at_the_altar_of_oblivion;
pub mod q00744_the_alligator_hunter_returns;
pub mod q00745_the_outlaws_are_incoming;
pub mod q00747_defending_the_forsaken_plains;
pub mod q00748_endless_revenge;
pub mod q00749_ties_with_the_guardians;
pub mod q00751_liberating_the_spirits;
mod q00754_assisting_the_rebel_forces;
mod q00755_in_need_of_petras;
mod q00756_top_quality_petra;
mod q00757_triols_movement;
mod q00758_the_fallen_kings_men;
mod q00759_the_dwarven_nightmare_continues;
mod q00760_block_the_exit;
pub mod q00761_assisting_the_golden_ram_army;
pub mod q00762_an_ominous_request;
pub mod q00763_a_daunting_task;
pub mod q00764_weakening_the_varka_silenos_forces;
pub mod q00765_weakening_the_ketra_orc_forces;
mod q00772_purifying_souls;
mod q00775_retrieving_the_chaos_fragment;
mod q00776_slay_dark_lord_ekimus;
mod q00777_slay_dark_lord_tiat;
mod q00778_operation_roaring_flame;
mod q00779_utilize_the_darkness_seed_of_destruction;
mod q00780_utilize_the_darkness_seed_of_infinity;
mod q00781_utilize_the_darkness_seed_of_annihilation;
mod q00782_utilize_the_darkness_seed_of_hellfire;
mod q00783_vestige_of_the_magic_power;
pub mod q00787_the_role_of_a_watcher;
mod q00789_waiting_for_paagrio;
mod q00790_obtaining_ferins_trust;
mod q00792_the_superion_giants;
mod q00816_plans_to_repair_the_stronghold;
mod q00817_black_atelia_research;
mod q00823_disappeared_race_new_fairy;
mod q00824_attack_the_command_post;
mod q00826_in_search_of_the_secret_weapon;
mod q00827_einhasads_order;
mod q00828_evas_blessing;
mod q00829_maphrs_salvation;
mod q00830_the_way_of_the_giants_pawn;
mod q00831_sayhas_scheme;
mod q00833_devils_treasure_tauti;
mod q00835_pitiable_melisa;
mod q00841_contamination_containment;
mod q00842_captive_demons;
mod q00843_giant_evolution_control;
mod q00844_giants_treasure;
mod q00845_sabotage_the_embryo_supplies;
mod q00846_building_up_strength;
pub mod q00901_how_lavasauruses_are_made;
pub mod q00902_reclaim_our_era;
mod q00903_the_call_of_antharas;
mod q00905_refined_dragon_blood;
mod q00906_the_call_of_valakas;
mod q00923_shinedust_extraction;
mod q00924_giant_of_the_restoration_room;
mod q00926_30_day_search_operation;
mod q00928_100_day_subjugation_operation;
mod q00930_disparaging_the_phantoms;
mod q00931_memories_of_the_wind;
mod q00932_sayhas_energy;
mod q00937_to_revive_the_fishing_guild;
mod q00938_the_fishermans_other_hobby;
pub mod q10273_good_day_to_fly;
pub mod q10274_collecting_in_the_air;
mod q10282_to_the_seed_of_annihilation;
pub mod q10283_request_of_ice_merchant;
pub mod q10284_acquisition_of_divine_sword;
pub mod q10285_meeting_sirra;
pub mod q10286_reunion_with_sirra;
pub mod q10287_story_of_those_left;
pub mod q10288_secret_mission;
pub mod q10289_fade_to_black;
mod q10290_land_dragon_conqueror;
mod q10291_fire_dragon_destroyer;
pub mod q10292_seven_signs_girl_of_doubt;
pub mod q10293_seven_signs_forbidden_book;
pub mod q10294_seven_signs_to_the_monastery;
pub mod q10295_seven_signs_solinas_tomb;
pub mod q10296_seven_signs_power_of_the_seal;
mod q10297_grand_opening_come_to_our_pub;
pub mod q10301_shadow_of_terror_blackish_red_fog;
pub mod q10302_unsettling_shadow_and_rumors;
pub mod q10303_crossroads_between_light_and_darkness;
pub mod q10304_for_forgotten_heroes;
pub mod q10305_unstoppable_futile_efforts;
pub mod q10306_the_corrupted_leader;
pub mod q10307_the_corrupted_leader_his_truth;
pub mod q10310_twisted_creation_tree;
pub mod q10311_peaceful_days_are_over;
pub mod q10312_abandoned_gods_creature;
pub mod q10315_to_the_prison_of_darkness;
pub mod q10316_undecaying_memory_of_the_past;
pub mod q10317_orbis_witch;
pub mod q10318_decaying_darkness;
pub mod q10320_lets_go_to_the_central_square;
pub mod q10321_qualifications_of_the_seeker;
pub mod q10330_to_the_ruins_of_ye_sagira;
pub mod q10331_start_of_fate;
pub mod q10332_tough_road;
pub mod q10333_disappeared_sakum;
pub mod q10334_reporting_the_status_of_the_windmill_hill;
pub mod q10335_request_to_find_sakum;
pub mod q10336_divided_sakum_kanilov;
pub mod q10337_sakums_impact;
pub mod q10338_seize_your_destiny;
mod q10351_owner_of_hall;
pub mod q10353_certification_of_value;
mod q10354_resurrected_owner_of_hall;
mod q10355_blacksmiths_soul_1;
mod q10356_blacksmiths_soul_2;
pub mod q10358_divided_sakum_poslof;
pub mod q10359_traces_of_evil;
pub mod q10360_certification_of_fate;
pub mod q10362_certification_of_the_seeker;
pub mod q10363_request_of_the_seeker;
pub mod q10364_obligations_of_the_seeker;
pub mod q10365_for_the_searchdog_king;
pub mod q10366_report_on_the_situation_at_the_ruins;
mod q10369_noblesse_soul_testing;
pub mod q10370_menacing_times;
pub mod q10371_grasp_thy_power;
pub mod q10372_purgatory_volvere;
mod q10373_exploring_the_dimension_sealing_the_dimension;
mod q10374_that_place_succubus;
mod q10375_succubus_disciples;
mod q10376_bloody_good_time;
pub mod q10377_the_invaded_execution_grounds;
pub mod q10378_weeding_work;
mod q10381_to_the_seed_of_hellfire;
mod q10382_day_of_liberation;
mod q10383_fergasons_offer;
mod q10384_an_audience_with_tauti;
pub mod q10385_red_thread_of_fate;
pub mod q10386_mysterious_journey;
pub mod q10387_soulless_one;
mod q10388_conspiracy_behind_door;
mod q10389_the_voice_of_authority;
pub mod q10390_kekropus_letter;
pub mod q10391_a_suspicious_helper;
pub mod q10392_failure_and_its_consequences;
pub mod q10393_kekropus_letter_a_clue_completed;
pub mod q10394_mutual_benefit;
pub mod q10395_not_a_traitor;
pub mod q10397_kekropus_letter_a_suspicious_badge;
pub mod q10398_a_suspicious_badge;
pub mod q10399_the_alphabet_of_the_giants;
pub mod q10401_kekropus_letter_decoding_the_badge;
pub mod q10402_nowhere_to_turn;
pub mod q10403_the_guardian_giant;
pub mod q10404_kekropus_letter_a_hidden_meaning;
pub mod q10405_kartias_seed;
pub mod q10406_before_darkness_bears_fruit;
pub mod q10408_kekropus_letter_the_swamp_of_screams;
pub mod q10409_a_suspicious_vagabond_in_the_swamp;
pub mod q10410_embryo_in_the_swamp_of_screams;
pub mod q10411_kekropus_letter_the_forest_of_the_dead;
pub mod q10412_a_suspicious_vagabond_in_the_forest;
pub mod q10413_embryo_in_the_forest_of_the_dead;
pub mod q10414_kekropus_letter_with_courage;
pub mod q10415_kekropus_letter_with_wisdom;
pub mod q10416_in_search_of_the_eye_of_argos;
pub mod q10417_daimon_the_white_eyed;
pub mod q10418_the_immortal_pirate_king;
pub mod q10419_kekropus_letter_kampfs_whereabouts;
pub mod q10420_the_varka_silenos_supporters;
pub mod q10421_assassination_of_the_varka_silenos_commander;
pub mod q10422_assassination_of_the_varka_silenos_chief;
mod q10423_embryo_stronghold_raid;
pub mod q10424_kekropus_letter_belos_whereabouts;
pub mod q10425_the_ketra_orc_supporters;
pub mod q10426_assassination_of_the_ketra_orc_commander;
pub mod q10427_assassination_of_the_ketra_orc_chief;
mod q10442_the_annihilated_plains_1;
mod q10443_the_annihilated_plains_2;
mod q10444_the_origin_of_monsters;
mod q10445_an_impending_threat;
mod q10446_hit_and_run;
mod q10447_timing_is_everything;
mod q10450_a_dark_ambition;
pub mod q10452_is_it_edible;
mod q10453_stopping_the_wind_dragon;
mod q10454_final_embryo_apostle;
mod q10455_elikias_letter;
mod q10456_operation_rescue;
mod q10457_kefensis_illusion;
mod q10459_a_sick_ambition;
pub mod q10460_return_of_the_alligator_hunter;
pub mod q10472_winds_of_fate_encroaching_shadows;
pub mod q10501_zaken_embroidered_soul_cloak;
pub mod q10502_freya_embroidered_soul_cloak;
pub mod q10503_frintezza_embroidered_soul_cloak;
mod q10504_jewel_of_antharas;
mod q10505_jewel_of_valakas;
pub mod q10521_queen_navaris_letter_varka_silenos_barracks;
pub mod q10522_the_dark_secret_of_varka_silenos;
pub mod q10523_the_assassination_of_the_varka_silenos_commander;
pub mod q10524_the_assassination_of_the_varka_silenos_commander_chief;
pub mod q10525_queen_navaris_letter_ketra_orc_outpost;
pub mod q10526_the_dark_secret_of_the_ketra_orcs;
pub mod q10527_the_assassination_of_the_ketra_orc_commander;
pub mod q10528_the_assassination_of_the_ketra_orc_chief;
mod q10529_ivory_towers_research_sea_of_spores_journal;
pub mod q10530_kekropus_letter_the_dragons_transition;
pub mod q10531_odd_happenings_at_dragon_valley;
pub mod q10532_uncovering_the_conspiracy;
pub mod q10534_hatchling_research;
mod q10535_blacksmiths_soul_3;
mod q10537_kamael_disarray;
mod q10538_giants_evolution;
mod q10539_energy_supply_cutoff_plan;
mod q10540_thwarting_mimirs_plan;
pub mod q10541_train_like_the_real_thing;
pub mod q10542_searching_for_new_power;
pub mod q10543_shedding_weight;
pub mod q10544_seeker_supplies;
mod q10552_challenge_balthus_knight;
mod q10553_what_matters_more_than_ability;
mod q10554_gift_for_you;
mod q10555_charge_at_antharas;
mod q10556_forgotten_power_start_of_fate;
mod q10557_new_power_winds_of_fate;
mod q10559_before_the_guide;
pub mod q10560_way_of_wandering_knight;
pub mod q10561_across_the_death_line;
pub mod q10562_take_up_arms;
pub mod q10566_best_choice;
mod q10568_kamaels_technological_advancement;
mod q10569_declaration_of_war;
mod q10571_strategic_reconciliation;
mod q10594_fergasons_scheme;
mod q10597_escape_to_the_shadow_of_the_mother_tree;
mod q10598_with_all_your_might;
mod q10599_thread_of_fate_hanging_on_the_mother_tree;
mod q10658_makkum_in_the_dimension;
mod q10701_the_road_to_destruction;
mod q10702_the_road_to_infinity;
mod q10703_bottle_of_istinas_soul;
mod q10704_bottle_of_octavis_soul;
mod q10705_bottle_of_tautis_soul;
pub mod q10707_flames_of_sorrow;
pub mod q10708_strengthen_the_barrier;
pub mod q10709_the_stolen_seed;
pub mod q10710_life_energy_repository;
pub mod q10732_a_foreign_land;
pub mod q10733_the_test_for_survival;
pub mod q10734_do_or_die;
pub mod q10735_a_special_power;
pub mod q10737_grakons_warehouse;
pub mod q10738_an_inner_beauty;
pub mod q10739_supply_and_demand;
pub mod q10740_never_forget;
pub mod q10741_a_draught_for_the_cold;
pub mod q10742_a_furry_friend;
pub mod q10743_strange_fungus;
pub mod q10744_stronger_than_steel;
pub mod q10745_the_secret_ingredients;
pub mod q10746_see_the_world;
mod q10748_mysterious_suggestion_1;
mod q10749_mysterious_suggestion_2;
pub mod q10751_winds_of_fate_encounters;
pub mod q10752_winds_of_fate_a_promise;
pub mod q10753_winds_of_fate_choices;
pub mod q10755_letters_from_the_queen_windy_hill;
pub mod q10756_an_interdimensional_draft;
pub mod q10757_quieting_the_storm;
pub mod q10758_the_oath_of_the_wind;
pub mod q10760_letters_from_the_queen_orc_barracks;
pub mod q10761_an_orc_in_love;
pub mod q10762_marionette_spirit;
pub mod q10763_terrifying_chertuba;
pub mod q10764_free_spirit;
mod q10766_a_new_craft;
mod q10767_a_whole_new_level_of_alchemy;
pub mod q10769_letters_from_the_queen_cruma_tower_part1;
pub mod q10770_in_search_of_the_grail;
pub mod q10771_volatile_power;
pub mod q10772_reports_from_cruma_tower_part1;
pub mod q10774_letters_from_the_queen_cruma_tower_part2;
pub mod q10775_in_search_of_an_ancient_giant;
pub mod q10776_the_wrath_of_the_giants;
pub mod q10777_reports_from_cruma_tower_part2;
pub mod q10779_letters_from_the_queen_sea_of_spores;
pub mod q10780_a_weakened_barrier;
pub mod q10781_ingredients_to_enforcements;
pub mod q10782_letters_from_the_queen_forsaken_plains;
pub mod q10783_traces_of_an_ambush;
pub mod q10784_the_broken_device;
pub mod q10785_letters_from_the_queen_fields_of_massacre;
pub mod q10786_resident_problem_solver;
pub mod q10787_a_spy_mission;
pub mod q10789_letters_from_the_queen_swamp_of_screams;
pub mod q10790_a_mercenary_helper;
pub mod q10791_the_man_of_mystery;
pub mod q10792_letters_from_the_queen_forest_of_the_dead;
pub mod q10793_save_the_souls;
pub mod q10794_investigate_the_forest;
pub mod q10795_letters_from_the_queen_wall_of_agros;
pub mod q10796_the_eye_that_defied_the_gods;
pub mod q10797_crossing_fate;
pub mod q10798_letters_from_the_queen_dragon_valley;
pub mod q10799_strange_things_afoot_in_the_valley;
pub mod q10800_reconnaissance_at_dragon_valley;
mod q10801_the_dimensional_warp_part_1;
mod q10802_the_dimensional_warp_part_2;
mod q10803_the_dimensional_warp_part_3;
mod q10804_the_dimensional_warp_part_4;
mod q10805_the_dimensional_warp_part_5;
mod q10806_the_dimensional_warp_part_6;
mod q10807_the_dimensional_warp_part_7;
mod q10811_exalted_one_who_faces_the_limit;
mod q10812_facing_sadness;
mod q10813_for_glory;
mod q10814_befitting_of_the_status;
mod q10815_step_up;
mod q10817_exalted_one_who_overcomes_the_limit;
mod q10818_confronting_a_giant_monster;
mod q10819_for_honor;
mod q10820_relationships_befitting_of_the_status;
mod q10821_helping_others;
mod q10823_exalted_one_who_shatters_the_limit;
mod q10824_confronting_the_greatest_danger;
mod q10825_for_victory;
mod q10826_luck_befitting_of_the_status;
mod q10827_step_up_to_lead;
mod q10829_in_search_of_the_cause;
mod q10830_the_lost_garden_of_spirits;
mod q10831_unbelievable_sight;
mod q10832_energy_of_sadness_and_anger;
mod q10833_put_the_queen_of_spirits_to_sleep;
mod q10836_disappeared_clan_member;
mod q10837_looking_for_the_blackbird_clan_member;
mod q10838_the_reason_for_not_being_able_to_get_out;
mod q10839_blackbirds_name_value;
mod q10840_time_to_recover;
mod q10841_deep_inside_atelia_fortress;
mod q10843_anomaly_in_the_enchanted_valley;
mod q10844_bloody_battle_seizing_supplies;
mod q10845_bloody_battle_rescue_the_smiths;
mod q10846_bloody_battle_meeting_the_commander;
mod q10848_trials_before_the_battle;
mod q10849_trials_for_adaptation;
mod q10851_elven_botany;
mod q10852_the_mother_tree_revival_project;
mod q10853_to_weaken_the_giants;
mod q10854_to_seize_the_fortress;
mod q10856_superion_appears;
mod q10857_secret_teleport;
mod q10858_queen_ramona_controller_of_the_vessel;
mod q10859_own_the_earth_and_the_heavens;
mod q10873_exalted_reaching_another_level;
mod q10874_against_the_new_enemy;
mod q10875_for_reputation;
mod q10876_leaders_grace;
mod q10877_break_through_crisis;
mod q10879_exalted_guide_to_power;
mod q10880_the_last_one_standing;
mod q10881_for_the_pride;
mod q10882_victory_collection;
mod q10883_immortal_honor;
pub(crate) mod queen_shyeed;
pub mod raina;
pub(crate) mod ramona;
pub mod remembrance_tower;
mod ruine;
pub mod sailren_altar;
pub mod saving_santa;
pub mod seal_of_shilen_missions;
pub mod seasonal_events;
pub(crate) mod seed_of_annihilation;
mod seed_of_destruction;
pub(crate) mod sel_mahum;
mod servitor_npcs;
pub mod shadow_weapons;
mod siege_guards;
pub(crate) mod sin_eater;
pub mod special_boss_missions;
pub mod spezion_cannons;
pub mod ssq_disciples_necropolis_past;
pub mod ssq_elcadias_tent;
pub mod ssq_hideout_of_the_dawn;
pub mod ssq_library_of_sages;
pub mod ssq_monastery_of_silence;
pub mod ssq_sanctum_of_the_lords_of_dawn;
mod star_stones;
mod statues;
mod story_of_freya;
mod story_of_tauti;
mod succubi;
pub mod swampland_dailies;
mod tainted_dimension;
mod talking_island_folk;
pub mod talking_island_past;
mod tarti_friend;
mod tauti_warzone;
mod teleport_to_fantasy;
mod teleport_to_race_track;
mod teleport_to_underground_coliseum;
pub mod teleport_with_charm;
mod teredor_warzone;
mod tersis_herald;
pub mod third_class_transfer_quest;
pub mod toyron;
pub(crate) mod training_camp;
pub mod trandon;
pub(crate) mod trasken;
mod tunatun;
pub mod tutorial;
pub mod tvt;
mod valakas_teleporters;
pub(crate) mod venom;
mod warrior_fishing_block;
mod weaver_olf;
mod wild_areas;
pub mod wyvern_manager;
pub mod ye_segira_teleport_device;
mod zenya;

use std::sync::Arc;

use crate::game_loop::quests::{QuestRegistry, QuestScript};

/// Java's `ScriptEngineManager.executeScriptList()` + the `Quest`
/// constructor self-registration, collapsed into one boot-time list.
pub fn build_registry() -> QuestRegistry {
    let mut scripts: Vec<Arc<dyn QuestScript>> = vec![
        Arc::new(q00032_an_obvious_lie::Q00032AnObviousLie),
        Arc::new(q00033_make_a_pair_of_dress_shoes::Q00033MakeAPairOfDressShoes),
        Arc::new(q00034_in_search_of_cloth::Q00034InSearchOfCloth),
        Arc::new(q00035_find_glittering_jewelry::Q00035FindGlitteringJewelry),
        Arc::new(q00036_make_a_sewing_kit::Q00036MakeASewingKit),
        Arc::new(q00037_make_formal_wear::Q00037MakeFormalWear),
        Arc::new(q00042_help_the_uncle::Q00042HelpTheUncle),
        Arc::new(q00043_help_the_sister::Q00043HelpTheSister),
        Arc::new(q00044_help_the_son::Q00044HelpTheSon),
        Arc::new(q00109_in_search_of_the_nest::Q00109InSearchOfTheNest),
        Arc::new(q00210_obtain_a_wolf_pet::Q00210ObtainAWolfPet),
        Arc::new(q00620_four_goblets::Q00620FourGoblets),
        Arc::new(q00623_the_finest_food::Q00623TheFinestFood),
        Arc::new(q00617_gather_the_flames::Q00617GatherTheFlames),
        Arc::new(q00622_specialty_liquor_delivery::Q00622SpecialtyLiquorDelivery),
        Arc::new(q00688_defeat_the_elrokian_raiders::Q00688DefeatTheElrokianRaiders),
        Arc::new(q00641_attack_sailren::Q00641AttackSailren),
        Arc::new(q00642_a_powerful_primeval_creature::Q00642APowerfulPrimevalCreature),
        Arc::new(q00110_to_the_primeval_isle::Q00110ToThePrimevalIsle),
        Arc::new(q00124_meeting_the_elroki::Q00124MeetingTheElroki),
        Arc::new(q00125_the_name_of_evil_1::Q00125TheNameOfEvil1),
        Arc::new(q00126_the_name_of_evil_2::Q00126TheNameOfEvil2),
        Arc::new(q00134_temple_missionary::Q00134TempleMissionary),
        Arc::new(q00135_temple_executor::Q00135TempleExecutor),
        Arc::new(q00137_temple_champion_part1::Q00137TempleChampionPart1),
        Arc::new(q00138_temple_champion_part2::Q00138TempleChampionPart2),
        Arc::new(q00139_shadow_fox_part1::Q00139ShadowFoxPart1),
        Arc::new(q00140_shadow_fox_part2::Q00140ShadowFoxPart2),
        Arc::new(q00141_shadow_fox_part3::Q00141ShadowFoxPart3),
        Arc::new(q00183_relic_exploration::Q00183RelicExploration),
        Arc::new(q00184_art_of_persuasion::Q00184ArtOfPersuasion),
        Arc::new(q00185_nikolas_cooperation::Q00185NikolasCooperation),
        Arc::new(q00186_contract_execution::Q00186ContractExecution),
        Arc::new(q00187_nikolas_heart::Q00187NikolasHeart),
        Arc::new(q00188_seal_removal::Q00188SealRemoval),
        Arc::new(q00189_contract_completion::Q00189ContractCompletion),
        Arc::new(q00190_lost_dream::Q00190LostDream),
        Arc::new(q00191_vain_conclusion::Q00191VainConclusion),
        Arc::new(q00745_the_outlaws_are_incoming::Q00745TheOutlawsAreIncoming),
        Arc::new(q10397_kekropus_letter_a_suspicious_badge::Q10397KekropusLetterASuspiciousBadge),
        Arc::new(q10398_a_suspicious_badge::Q10398ASuspiciousBadge),
        Arc::new(q10399_the_alphabet_of_the_giants::Q10399TheAlphabetOfTheGiants),
        Arc::new(q10707_flames_of_sorrow::Q10707FlamesOfSorrow),
        Arc::new(q10708_strengthen_the_barrier::Q10708StrengthenTheBarrier),
        Arc::new(q10779_letters_from_the_queen_sea_of_spores::Q10779LettersFromTheQueenSeaOfSpores),
        Arc::new(q10780_a_weakened_barrier::Q10780AWeakenedBarrier),
        Arc::new(q10781_ingredients_to_enforcements::Q10781IngredientsToEnforcements),
        Arc::new(q00747_defending_the_forsaken_plains::Q00747DefendingTheForsakenPlains),
        Arc::new(q10401_kekropus_letter_decoding_the_badge::Q10401KekropusLetterDecodingTheBadge),
        Arc::new(q10402_nowhere_to_turn::Q10402NowhereToTurn),
        Arc::new(q10403_the_guardian_giant::Q10403TheGuardianGiant),
        Arc::new(q10709_the_stolen_seed::Q10709TheStolenSeed),
        Arc::new(q10782_letters_from_the_queen_forsaken_plains::Q10782LettersFromTheQueenForsakenPlains),
        Arc::new(q10783_traces_of_an_ambush::Q10783TracesOfAnAmbush),
        Arc::new(q10784_the_broken_device::Q10784TheBrokenDevice),
        Arc::new(q00482_recertification_of_value::Q00482RecertificationOfValue),
        Arc::new(q00483_intended_tactic::Q00483IntendedTactic),
        Arc::new(q10353_certification_of_value::Q10353CertificationOfValue),
        Arc::new(q00136_more_than_meets_the_eye::Q00136MoreThanMeetsTheEye),
        Arc::new(q00371_shrieks_of_ghosts::Q00371ShrieksOfGhosts),
        Arc::new(q00115_the_other_side_of_truth::Q00115TheOtherSideOfTruth),
        Arc::new(q00648_an_ice_merchants_dream::Q00648AnIceMerchantsDream),
        Arc::new(q00386_stolen_dignity::Q00386StolenDignity),
        Arc::new(q00663_seductive_whispers::Q00663SeductiveWhispers),
        Arc::new(q00015_sweet_whispers::Q00015SweetWhispers),
        Arc::new(q00470_divinity_protector::Q00470DivinityProtector),
        Arc::new(q00474_waiting_for_the_summer::Q00474WaitingForTheSummer),
        Arc::new(q00618_into_the_flame::Q00618IntoTheFlame),
        Arc::new(q00627_heart_in_search_of_power::Q00627HeartInSearchOfPower),
        Arc::new(q10404_kekropus_letter_a_hidden_meaning::Q10404KekropusLetterAHiddenMeaning),
        Arc::new(q10405_kartias_seed::Q10405KartiasSeed),
        Arc::new(q10406_before_darkness_bears_fruit::Q10406BeforeDarknessBearsFruit),
        Arc::new(q10710_life_energy_repository::Q10710LifeEnergyRepository),
        Arc::new(q10785_letters_from_the_queen_fields_of_massacre::Q10785LettersFromTheQueenFieldsOfMassacre),
        Arc::new(q10786_resident_problem_solver::Q10786ResidentProblemSolver),
        Arc::new(q10787_a_spy_mission::Q10787ASpyMission),
        Arc::new(q00016_the_coming_darkness::Q00016TheComingDarkness),
        Arc::new(q00017_light_and_darkness::Q00017LightAndDarkness),
        Arc::new(q00748_endless_revenge::Q00748EndlessRevenge),
        Arc::new(q10408_kekropus_letter_the_swamp_of_screams::Q10408KekropusLetterTheSwampOfScreams),
        Arc::new(q10409_a_suspicious_vagabond_in_the_swamp::Q10409ASuspiciousVagabondInTheSwamp),
        Arc::new(q10410_embryo_in_the_swamp_of_screams::Q10410EmbryoInTheSwampOfScreams),
        Arc::new(q10411_kekropus_letter_the_forest_of_the_dead::Q10411KekropusLetterTheForestOfTheDead),
        Arc::new(q10412_a_suspicious_vagabond_in_the_forest::Q10412ASuspiciousVagabondInTheForest),
        Arc::new(q10413_embryo_in_the_forest_of_the_dead::Q10413EmbryoInTheForestOfTheDead),
        Arc::new(q10789_letters_from_the_queen_swamp_of_screams::Q10789LettersFromTheQueenSwampOfScreams),
        Arc::new(q10790_a_mercenary_helper::Q10790AMercenaryHelper),
        Arc::new(q10791_the_man_of_mystery::Q10791TheManOfMystery),
        Arc::new(q10792_letters_from_the_queen_forest_of_the_dead::Q10792LettersFromTheQueenForestOfTheDead),
        Arc::new(q10793_save_the_souls::Q10793SaveTheSouls),
        Arc::new(q10794_investigate_the_forest::Q10794InvestigateTheForest),
        Arc::new(q10414_kekropus_letter_with_courage::Q10414KekropusLetterWithCourage),
        Arc::new(q10415_kekropus_letter_with_wisdom::Q10415KekropusLetterWithWisdom),
        Arc::new(q10416_in_search_of_the_eye_of_argos::Q10416InSearchOfTheEyeOfArgos),
        Arc::new(q10417_daimon_the_white_eyed::Q10417DaimonTheWhiteEyed),
        Arc::new(q10795_letters_from_the_queen_wall_of_agros::Q10795LettersFromTheQueenWallOfAgros),
        Arc::new(q10796_the_eye_that_defied_the_gods::Q10796TheEyeThatDefiedTheGods),
        Arc::new(q10797_crossing_fate::Q10797CrossingFate),
        Arc::new(q00031_secret_buried_in_the_swamp::Q00031SecretBuriedInTheSwamp),
        Arc::new(q00476_plain_mission::Q00476PlainMission),
        Arc::new(q00485_hot_spring_water::Q00485HotSpringWater),
        Arc::new(q00621_egg_delivery::Q00621EggDelivery),
        Arc::new(q00761_assisting_the_golden_ram_army::Q00761AssistingTheGoldenRamArmy),
        Arc::new(q00762_an_ominous_request::Q00762AnOminousRequest),
        Arc::new(q00763_a_daunting_task::Q00763ADauntingTask),
        Arc::new(q00013_parcel_delivery::Q00013ParcelDelivery),
        Arc::new(q00119_last_imperial_prince::Q00119LastImperialPrince),
        Arc::new(q00488_wonders_of_caring::Q00488WondersOfCaring),
        Arc::new(q00489_in_this_quiet_place::Q00489InThisQuietPlace),
        Arc::new(q10273_good_day_to_fly::Q10273GoodDayToFly),
        Arc::new(q10274_collecting_in_the_air::Q10274CollectingInTheAir),
        Arc::new(q00551_olympiad_starter::Q00551OlympiadStarter),
        Arc::new(q00553_olympiad_undefeated::Q00553OlympiadUndefeated),
        Arc::new(q10419_kekropus_letter_kampfs_whereabouts::Q10419KekropusLetterKampfsWhereabouts),
        Arc::new(q10420_the_varka_silenos_supporters::Q10420TheVarkaSilenosSupporters),
        Arc::new(q10421_assassination_of_the_varka_silenos_commander::Q10421AssassinationOfTheVarkaSilenosCommander),
        Arc::new(q10422_assassination_of_the_varka_silenos_chief::Q10422AssassinationOfTheVarkaSilenosChief),
        Arc::new(q10424_kekropus_letter_belos_whereabouts::Q10424KekropusLetterBelosWhereabouts),
        Arc::new(q10425_the_ketra_orc_supporters::Q10425TheKetraOrcSupporters),
        Arc::new(q10426_assassination_of_the_ketra_orc_commander::Q10426AssassinationOfTheKetraOrcCommander),
        Arc::new(q10427_assassination_of_the_ketra_orc_chief::Q10427AssassinationOfTheKetraOrcChief),
        Arc::new(q10521_queen_navaris_letter_varka_silenos_barracks::Q10521QueenNavarisLetterVarkaSilenosBarracks),
        Arc::new(q10522_the_dark_secret_of_varka_silenos::Q10522TheDarkSecretOfVarkaSilenos),
        Arc::new(q10523_the_assassination_of_the_varka_silenos_commander::Q10523TheAssassinationOfTheVarkaSilenosCommander),
        Arc::new(q10524_the_assassination_of_the_varka_silenos_commander_chief::Q10524TheAssassinationOfTheVarkaSilenosCommanderChief),
        Arc::new(q10525_queen_navaris_letter_ketra_orc_outpost::Q10525QueenNavarisLetterKetraOrcOutpost),
        Arc::new(q10526_the_dark_secret_of_the_ketra_orcs::Q10526TheDarkSecretOfTheKetraOrcs),
        Arc::new(q10527_the_assassination_of_the_ketra_orc_commander::Q10527TheAssassinationOfTheKetraOrcCommander),
        Arc::new(q10528_the_assassination_of_the_ketra_orc_chief::Q10528TheAssassinationOfTheKetraOrcChief),
        Arc::new(q00491_in_nomine_patris::Q00491InNominePatris),
        Arc::new(q10370_menacing_times::Q10370MenacingTimes),
        Arc::new(q10371_grasp_thy_power::Q10371GraspThyPower),
        Arc::new(q10372_purgatory_volvere::Q10372PurgatoryVolvere),
        Arc::new(q00061_law_enforcement::Q00061LawEnforcement),
        Arc::new(q00764_weakening_the_varka_silenos_forces::Q00764WeakeningTheVarkaSilenosForces),
        Arc::new(q00765_weakening_the_ketra_orc_forces::Q00765WeakeningTheKetraOrcForces),
        Arc::new(q00901_how_lavasauruses_are_made::Q00901HowLavasaurusesAreMade),
        Arc::new(q00254_legendary_tales::Q00254LegendaryTales),
        Arc::new(q00450_grave_robber_rescue::Q00450GraveRobberRescue),
        Arc::new(q00451_luciens_altar::Q00451LuciensAltar),
        Arc::new(q00455_wings_of_sand::Q00455WingsOfSand),
        Arc::new(q00492_tomb_raiders::Q00492TombRaiders),
        Arc::new(q00645_ghosts_of_batur::Q00645GhostsOfBatur),
        Arc::new(q00902_reclaim_our_era::Q00902ReclaimOurEra),
        Arc::new(q10501_zaken_embroidered_soul_cloak::Q10501ZakenEmbroideredSoulCloak),
        Arc::new(q10503_frintezza_embroidered_soul_cloak::Q10503FrintezzaEmbroideredSoulCloak),
        Arc::new(q00192_seven_signs_series_of_doubt::Q00192SevenSignsSeriesOfDoubt),
        Arc::new(q00193_seven_signs_dying_message::Q00193SevenSignsDyingMessage),
        Arc::new(q00194_seven_signs_mammons_contract::Q00194SevenSignsMammonsContract),
        Arc::new(q00195_seven_signs_secret_ritual_of_the_priests::Q00195SevenSignsSecretRitualOfThePriests),
        Arc::new(q00196_seven_signs_seal_of_the_emperor::Q00196SevenSignsSealOfTheEmperor),
        Arc::new(q00197_seven_signs_the_sacred_book_of_seal::Q00197SevenSignsTheSacredBookOfSeal),
        Arc::new(q10452_is_it_edible::Q10452IsItEdible),
        Arc::new(q10530_kekropus_letter_the_dragons_transition::Q10530KekropusLetterTheDragonsTransition),
        Arc::new(q10531_odd_happenings_at_dragon_valley::Q10531OddHappeningsAtDragonValley),
        Arc::new(q10532_uncovering_the_conspiracy::Q10532UncoveringTheConspiracy),
        Arc::new(q10534_hatchling_research::Q10534HatchlingResearch),
        Arc::new(q10798_letters_from_the_queen_dragon_valley::Q10798LettersFromTheQueenDragonValley),
        Arc::new(q10799_strange_things_afoot_in_the_valley::Q10799StrangeThingsAfootInTheValley),
        Arc::new(q10800_reconnaissance_at_dragon_valley::Q10800ReconnaissanceAtDragonValley),
        Arc::new(q00146_the_zero_hour::Q00146TheZeroHour),
        Arc::new(q00240_im_the_only_one_you_can_trust::Q00240ImTheOnlyOneYouCanTrust),
        Arc::new(q00310_only_what_remains::Q00310OnlyWhatRemains),
        Arc::new(q00787_the_role_of_a_watcher::Q00787TheRoleOfAWatcher),
        Arc::new(q10502_freya_embroidered_soul_cloak::Q10502FreyaEmbroideredSoulCloak),
        Arc::new(q00019_go_to_the_pastureland::Q00019GoToThePastureland),
        Arc::new(q00020_bring_up_with_love::Q00020BringUpWithLove),
        Arc::new(q00237_winds_of_change::Q00237WindsOfChange),
        Arc::new(q00238_success_failure_of_business::Q00238SuccessFailureOfBusiness),
        Arc::new(q00239_wont_you_join_us::Q00239WontYouJoinUs),
        Arc::new(q00631_delicious_top_choice_meat::Q00631DeliciousTopChoiceMeat),
        Arc::new(q00270_the_one_who_ends_silence::Q00270TheOneWhoEndsSilence),
        Arc::new(q00278_home_security::Q00278HomeSecurity),
        Arc::new(q00452_finding_the_lost_soldiers::Q00452FindingTheLostSoldiers),
        Arc::new(q00457_lost_and_found::Q00457LostAndFound),
        Arc::new(q00464_oath::Q00464Oath),
        Arc::new(q10288_secret_mission::Q10288SecretMission),
        Arc::new(q10418_the_immortal_pirate_king::Q10418TheImmortalPirateKing),
        Arc::new(q10283_request_of_ice_merchant::Q10283RequestOfIceMerchant),
        Arc::new(q10284_acquisition_of_divine_sword::Q10284AcquisitionOfDivineSword),
        Arc::new(q10285_meeting_sirra::Q10285MeetingSirra),
        Arc::new(q10289_fade_to_black::Q10289FadeToBlack),
        Arc::new(jinia_guild_hideout::HIDEOUT_1),
        Arc::new(jinia_guild_hideout::HIDEOUT_2),
        Arc::new(mithril_mine::MithrilMine),
        Arc::new(ice_queens_castle::IceQueensCastle),
        Arc::new(freyas_steward::FreyasSteward),
        Arc::new(freya_jinia::FreyaJinia),
        Arc::new(q10286_reunion_with_sirra::Q10286ReunionWithSirra),
        Arc::new(q10287_story_of_those_left::Q10287StoryOfThoseLeft),
        Arc::new(jinia_guild_hideout::HIDEOUT_3),
        Arc::new(jinia_guild_hideout::HIDEOUT_4),
        Arc::new(ice_queens_castle_battle::IceQueensCastleBattle),
        Arc::new(freya_sirra::FreyaSirra),
        Arc::new(q00454_completely_lost::Q00454CompletelyLost),
        Arc::new(q00198_seven_signs_embryo::Q00198SevenSignsEmbryo),
        Arc::new(q10292_seven_signs_girl_of_doubt::Q10292SevenSignsGirlOfDoubt),
        Arc::new(ssq_hideout_of_the_dawn::SsqHideoutOfTheDawn),
        Arc::new(ssq_elcadias_tent::SsqElcadiasTent),
        Arc::new(q10293_seven_signs_forbidden_book::Q10293SevenSignsForbiddenBook),
        Arc::new(ssq_library_of_sages::SsqLibraryOfSages),
        Arc::new(ssq_disciples_necropolis_past::SsqDisciplesNecropolisPast),
        Arc::new(ssq_sanctum_of_the_lords_of_dawn::SsqSanctumOfTheLordsOfDawn),
        Arc::new(talking_island_past::TalkingIslandPast),
        Arc::new(nursery::Nursery),
        Arc::new(chamber_of_delusion::EAST),
        Arc::new(chamber_of_delusion::WEST),
        Arc::new(chamber_of_delusion::SOUTH),
        Arc::new(chamber_of_delusion::NORTH),
        Arc::new(chamber_of_delusion::SQUARE),
        Arc::new(chamber_of_delusion::TOWER),
        Arc::new(dark_cloud_mansion::DarkCloudMansion),
        Arc::new(altar_of_shilen::AltarOfShilen),
        Arc::new(ashen_shadow_revolutionaries::AshenShadowRevolutionaries),
        Arc::new(command_post::CommandPost),
        Arc::new(dimensional_wrap::DimensionalWrap),
        Arc::new(dimensional_wrap::DimensionalTrap),
        Arc::new(dimensional_wrap::DimensionalArchon),
        Arc::new(dimension_makkum::DimensionMakkum),
        Arc::new(tainted_dimension::TaintedDimension),
        Arc::new(castle_dungeon::CastleDungeon),
        Arc::new(fortress_dungeon::FortressDungeon),
        Arc::new(messiah_outer::MessiahOuter),
        Arc::new(memory_of_disaster::MemoryOfDisaster),
        Arc::new(hatchling_nests::HatchlingNest),
        Arc::new(hatchling_nests::HatchlingCage),
        Arc::new(antharas_nest::AntharasNest),
        Arc::new(tarti_friend::TartiFriend),
        Arc::new(balthus_npcs::BalthusStigMach),
        Arc::new(balthus_npcs::BalthusTarti),
        Arc::new(balthus_powers::HALLS[0]),
        Arc::new(balthus_powers::HALLS[1]),
        Arc::new(balthus_powers::HALLS[2]),
        Arc::new(balthus_powers::HALLS[3]),
        Arc::new(balthus_powers::HALLS[4]),
        Arc::new(balthus_powers::HALLS[5]),
        Arc::new(balthus_powers::HALLS[6]),
        Arc::new(balthus_powers::HALLS[7]),
        Arc::new(balthus_powers::FaeronVillage),
        Arc::new(mystic_tavern::MysticTavern),
        Arc::new(story_of_freya::StoryOfFreya),
        Arc::new(story_of_tauti::StoryOfTauti),
        Arc::new(crystal_caverns::EntrancePortalToCrystalCaverns),
        Arc::new(crystal_caverns_coral_garden::CoralGarden),
        Arc::new(crystal_caverns_emerald_square::EmeraldSquare),
        Arc::new(crystal_caverns_steam_corridor::SteamCorridor),
        Arc::new(nightmare_kamaloka::NightmareKamaloka),
        Arc::new(q10294_seven_signs_to_the_monastery::Q10294SevenSignsToTheMonastery),
        Arc::new(q10295_seven_signs_solinas_tomb::Q10295SevenSignsSolinasTomb),
        Arc::new(q10296_seven_signs_power_of_the_seal::Q10296SevenSignsPowerOfTheSeal),
        Arc::new(ssq_monastery_of_silence::SsqMonasteryOfSilence),
        Arc::new(q00665_basic_training_for_hunter_guild_member::Q00665BasicTraining),
        Arc::new(hunter_guild_hunts::Q00666),
        Arc::new(q00667_how_to_cover_shilens_eyes::Q00667HowToCoverShilensEyes),
        Arc::new(hunter_guild_hunts::Q00668),
        Arc::new(hunter_guild_hunts::Q00669),
        Arc::new(hunter_guild_hunts::Q00670),
        Arc::new(hunter_guild_hunts::Q00671),
        Arc::new(hunter_guild_hunts::Q00672),
        Arc::new(hunter_guild_hunts::Q00673),
        Arc::new(
            q00561_basic_mission_harnak_underground_ruins::Q00561BasicMissionHarnakUndergroundRuins,
        ),
        Arc::new(altar_and_fairy_missions::Q00562),
        Arc::new(q00563_basic_mission_bloody_swampland::Q00563BasicMissionBloodySwampland),
        Arc::new(q00580_beyond_the_memories::Q00580BeyondTheMemories),
        Arc::new(swampland_dailies::Q00581),
        Arc::new(swampland_dailies::Q00582),
        Arc::new(swampland_dailies::Q00583),
        Arc::new(swampland_dailies::Q00584),
        Arc::new(altar_and_fairy_missions::Q00565),
        Arc::new(altar_and_fairy_missions::Q00566),
        Arc::new(special_boss_missions::Q00571),
        Arc::new(special_boss_missions::Q00572),
        Arc::new(special_boss_missions::Q00573),
        Arc::new(special_boss_missions::Q00574),
        Arc::new(special_boss_missions::Q00576),
        Arc::new(fairy_settlement_dailies::Q00585),
        Arc::new(fairy_settlement_dailies::Q00586),
        Arc::new(fairy_settlement_dailies::Q00773ToCalmTheFlood),
        Arc::new(fairy_settlement_dailies::Q00774),
        Arc::new(large_cocoon::LargeCocoon),
        // Before the labyrinth, whose script may close it on the boss's death.
        // Ahead of the fights below, whose end clears the field they count in.
        Arc::new(q00040_a_special_order::Q00040ASpecialOrder),
        Arc::new(q00128_pailaka_song_of_ice_and_fire::Q00128PailakaSongOfIceAndFire),
        Arc::new(q00129_pailaka_devils_legacy::Q00129PailakaDevilsLegacy),
        Arc::new(q00142_fallen_angel_request_of_dawn::Q00142FallenAngelRequestOfDawn),
        Arc::new(q00143_fallen_angel_request_of_dusk::Q00143FallenAngelRequestOfDusk),
        Arc::new(q00144_pailaka_injured_dragon::Q00144PailakaInjuredDragon),
        Arc::new(q00177_split_destiny::Q00177SplitDestiny),
        Arc::new(q00181_devils_strike_back_advent_of_balok::Q00181DevilsStrikeBackAdventOfBalok),
        Arc::new(q00337_audience_with_the_land_dragon::Q00337AudienceWithTheLandDragon),
        Arc::new(q00453_not_strong_enough_alone::Q00453NotStrongEnoughAlone),
        Arc::new(q00456_dont_know_dont_care::Q00456DontKnowDontCare),
        Arc::new(q00458_perfect_form::Q00458PerfectForm),
        Arc::new(q00471_breaking_through_the_emerald_square::Q00471BreakingThroughTheEmeraldSquare),
        Arc::new(q00472_challenge_steam_corridor::Q00472ChallengeSteamCorridor),
        Arc::new(q00473_in_the_coral_garden::Q00473InTheCoralGarden),
        Arc::new(q00500_brothers_bound_in_chains::Q00500BrothersBoundInChains),
        Arc::new(q00511_awl_under_foot::Q00511AwlUnderFoot),
        Arc::new(q00512_blade_under_foot::Q00512BladeUnderFoot),
        Arc::new(q00674_changes_in_the_shadow_of_the_mother_tree::Q00674ChangesInTheShadowOfTheMotherTree),
        Arc::new(q00675_what_the_thread_of_the_past_shows::Q00675WhatTheThreadOfThePastShows),
        Arc::new(q00726_light_within_the_darkness::Q00726LightWithinTheDarkness),
        Arc::new(q00727_hope_within_the_darkness::Q00727HopeWithinTheDarkness),
        Arc::new(q00737_a_sword_hidden_in_a_smile::Q00737ASwordHiddenInASmile),
        Arc::new(q00738_dimensional_exploration_of_the_unworldly_visitors::Q00738DimensionalExplorationOfTheUnworldlyVisitors),
        Arc::new(q00743_at_the_altar_of_oblivion::Q00743AtTheAltarOfOblivion),
        Arc::new(q00757_triols_movement::Q00757TriolsMovement),
        Arc::new(q00758_the_fallen_kings_men::Q00758TheFallenKingsMen),
        Arc::new(q00760_block_the_exit::Q00760BlockTheExit),
        Arc::new(q00772_purifying_souls::Q00772PurifyingSouls),
        Arc::new(q00775_retrieving_the_chaos_fragment::Q00775RetrievingTheChaosFragment),
        Arc::new(q00776_slay_dark_lord_ekimus::Q00776SlayDarkLordEkimus),
        Arc::new(q00778_operation_roaring_flame::Q00778OperationRoaringFlame),
        Arc::new(q00780_utilize_the_darkness_seed_of_infinity::Q00780UtilizeTheDarknessSeedOfInfinity),
        Arc::new(q00781_utilize_the_darkness_seed_of_annihilation::Q00781UtilizeTheDarknessSeedOfAnnihilation),
        Arc::new(q00783_vestige_of_the_magic_power::Q00783VestigeOfTheMagicPower),
        Arc::new(q00789_waiting_for_paagrio::Q00789WaitingForPaagrio),
        Arc::new(q00790_obtaining_ferins_trust::Q00790ObtainingFerinsTrust),
        Arc::new(q00792_the_superion_giants::Q00792TheSuperionGiants),
        Arc::new(q00816_plans_to_repair_the_stronghold::Q00816PlansToRepairTheStronghold),
        Arc::new(q00817_black_atelia_research::Q00817BlackAteliaResearch),
        Arc::new(q00823_disappeared_race_new_fairy::Q00823DisappearedRaceNewFairy),
        Arc::new(q00824_attack_the_command_post::Q00824AttackTheCommandPost),
        Arc::new(q00826_in_search_of_the_secret_weapon::Q00826InSearchOfTheSecretWeapon),
        Arc::new(q00827_einhasads_order::Q00827EinhasadsOrder),
        Arc::new(q00828_evas_blessing::Q00828EvasBlessing),
        Arc::new(q00829_maphrs_salvation::Q00829MaphrsSalvation),
        Arc::new(q00830_the_way_of_the_giants_pawn::Q00830TheWayOfTheGiantsPawn),
        Arc::new(q00831_sayhas_scheme::Q00831SayhasScheme),
        Arc::new(q00833_devils_treasure_tauti::Q00833DevilsTreasureTauti),
        Arc::new(q00835_pitiable_melisa::Q00835PitiableMelisa),
        Arc::new(q00841_contamination_containment::Q00841ContaminationContainment),
        Arc::new(q00842_captive_demons::Q00842CaptiveDemons),
        Arc::new(q00843_giant_evolution_control::Q00843GiantEvolutionControl),
        Arc::new(q00844_giants_treasure::Q00844GiantsTreasure),
        Arc::new(q00845_sabotage_the_embryo_supplies::Q00845SabotageTheEmbryoSupplies),
        Arc::new(q00846_building_up_strength::Q00846BuildingUpStrength),
        Arc::new(q00903_the_call_of_antharas::Q00903TheCallOfAntharas),
        Arc::new(q00905_refined_dragon_blood::Q00905RefinedDragonBlood),
        Arc::new(q00906_the_call_of_valakas::Q00906TheCallOfValakas),
        Arc::new(q00923_shinedust_extraction::Q00923ShinedustExtraction),
        Arc::new(q00924_giant_of_the_restoration_room::Q00924GiantOfTheRestorationRoom),
        Arc::new(q00926_30_day_search_operation::Q0092630DaySearchOperation),
        Arc::new(q00928_100_day_subjugation_operation::Q00928100DaySubjugationOperation),
        Arc::new(q00930_disparaging_the_phantoms::Q00930DisparagingThePhantoms),
        Arc::new(q00931_memories_of_the_wind::Q00931MemoriesOfTheWind),
        Arc::new(q00932_sayhas_energy::Q00932SayhasEnergy),
        Arc::new(q00937_to_revive_the_fishing_guild::Q00937ToReviveTheFishingGuild),
        Arc::new(q00938_the_fishermans_other_hobby::Q00938TheFishermansOtherHobby),
        Arc::new(q10282_to_the_seed_of_annihilation::Q10282ToTheSeedOfAnnihilation),
        Arc::new(q10290_land_dragon_conqueror::Q10290LandDragonConqueror),
        Arc::new(q10291_fire_dragon_destroyer::Q10291FireDragonDestroyer),
        Arc::new(q10297_grand_opening_come_to_our_pub::Q10297GrandOpeningComeToOurPub),
        Arc::new(q10355_blacksmiths_soul_1::Q10355BlacksmithsSoul1),
        Arc::new(q10356_blacksmiths_soul_2::Q10356BlacksmithsSoul2),
        Arc::new(q10369_noblesse_soul_testing::Q10369NoblesseSoulTesting),
        Arc::new(q10373_exploring_the_dimension_sealing_the_dimension::Q10373ExploringTheDimensionSealingTheDimension),
        Arc::new(q10374_that_place_succubus::Q10374ThatPlaceSuccubus),
        Arc::new(q10375_succubus_disciples::Q10375SuccubusDisciples),
        Arc::new(q10376_bloody_good_time::Q10376BloodyGoodTime),
        Arc::new(q10388_conspiracy_behind_door::Q10388ConspiracyBehindDoor),
        Arc::new(q10389_the_voice_of_authority::Q10389TheVoiceOfAuthority),
        Arc::new(q10423_embryo_stronghold_raid::Q10423EmbryoStrongholdRaid),
        Arc::new(q10442_the_annihilated_plains_1::Q10442TheAnnihilatedPlains1),
        Arc::new(q10443_the_annihilated_plains_2::Q10443TheAnnihilatedPlains2),
        Arc::new(q10444_the_origin_of_monsters::Q10444TheOriginOfMonsters),
        Arc::new(q10445_an_impending_threat::Q10445AnImpendingThreat),
        Arc::new(q10446_hit_and_run::Q10446HitAndRun),
        Arc::new(q10447_timing_is_everything::Q10447TimingIsEverything),
        Arc::new(q10450_a_dark_ambition::Q10450ADarkAmbition),
        Arc::new(q10453_stopping_the_wind_dragon::Q10453StoppingTheWindDragon),
        Arc::new(q10454_final_embryo_apostle::Q10454FinalEmbryoApostle),
        Arc::new(q10456_operation_rescue::Q10456OperationRescue),
        Arc::new(q10457_kefensis_illusion::Q10457KefensisIllusion),
        Arc::new(q10504_jewel_of_antharas::Q10504JewelOfAntharas),
        Arc::new(q10505_jewel_of_valakas::Q10505JewelOfValakas),
        Arc::new(q10529_ivory_towers_research_sea_of_spores_journal::Q10529IvoryTowersResearchSeaOfSporesJournal),
        Arc::new(q10535_blacksmiths_soul_3::Q10535BlacksmithsSoul3),
        Arc::new(q10537_kamael_disarray::Q10537KamaelDisarray),
        Arc::new(q10538_giants_evolution::Q10538GiantsEvolution),
        Arc::new(q10539_energy_supply_cutoff_plan::Q10539EnergySupplyCutoffPlan),
        Arc::new(q10540_thwarting_mimirs_plan::Q10540ThwartingMimirsPlan),
        Arc::new(q10552_challenge_balthus_knight::Q10552ChallengeBalthusKnight),
        Arc::new(q10553_what_matters_more_than_ability::Q10553WhatMattersMoreThanAbility),
        Arc::new(q10554_gift_for_you::Q10554GiftForYou),
        Arc::new(q10555_charge_at_antharas::Q10555ChargeAtAntharas),
        Arc::new(q10556_forgotten_power_start_of_fate::Q10556ForgottenPowerStartOfFate),
        Arc::new(q10557_new_power_winds_of_fate::Q10557NewPowerWindsOfFate),
        Arc::new(q10559_before_the_guide::Q10559BeforeTheGuide),
        Arc::new(q10568_kamaels_technological_advancement::Q10568KamaelsTechnologicalAdvancement),
        Arc::new(q10569_declaration_of_war::Q10569DeclarationOfWar),
        Arc::new(q10597_escape_to_the_shadow_of_the_mother_tree::Q10597EscapeToTheShadowOfTheMotherTree),
        Arc::new(q10598_with_all_your_might::Q10598WithAllYourMight),
        Arc::new(q10599_thread_of_fate_hanging_on_the_mother_tree::Q10599ThreadOfFateHangingOnTheMotherTree),
        Arc::new(q10658_makkum_in_the_dimension::Q10658MakkumInTheDimension),
        Arc::new(q10701_the_road_to_destruction::Q10701TheRoadToDestruction),
        Arc::new(q10702_the_road_to_infinity::Q10702TheRoadToInfinity),
        Arc::new(q10748_mysterious_suggestion_1::Q10748MysteriousSuggestion1),
        Arc::new(q10749_mysterious_suggestion_2::Q10749MysteriousSuggestion2),
        Arc::new(q10766_a_new_craft::Q10766ANewCraft),
        Arc::new(q10767_a_whole_new_level_of_alchemy::Q10767AWholeNewLevelOfAlchemy),
        Arc::new(q10801_the_dimensional_warp_part_1::Q10801TheDimensionalWarpPart1),
        Arc::new(q10802_the_dimensional_warp_part_2::Q10802TheDimensionalWarpPart2),
        Arc::new(q10803_the_dimensional_warp_part_3::Q10803TheDimensionalWarpPart3),
        Arc::new(q10804_the_dimensional_warp_part_4::Q10804TheDimensionalWarpPart4),
        Arc::new(q10805_the_dimensional_warp_part_5::Q10805TheDimensionalWarpPart5),
        Arc::new(q10806_the_dimensional_warp_part_6::Q10806TheDimensionalWarpPart6),
        Arc::new(q10807_the_dimensional_warp_part_7::Q10807TheDimensionalWarpPart7),
        Arc::new(q10811_exalted_one_who_faces_the_limit::Q10811ExaltedOneWhoFacesTheLimit),
        Arc::new(q10812_facing_sadness::Q10812FacingSadness),
        Arc::new(q10813_for_glory::Q10813ForGlory),
        Arc::new(q10814_befitting_of_the_status::Q10814BefittingOfTheStatus),
        Arc::new(q10815_step_up::Q10815StepUp),
        Arc::new(q10817_exalted_one_who_overcomes_the_limit::Q10817ExaltedOneWhoOvercomesTheLimit),
        Arc::new(q10818_confronting_a_giant_monster::Q10818ConfrontingAGiantMonster),
        Arc::new(q10819_for_honor::Q10819ForHonor),
        Arc::new(q10820_relationships_befitting_of_the_status::Q10820RelationshipsBefittingOfTheStatus),
        Arc::new(q10821_helping_others::Q10821HelpingOthers),
        Arc::new(q10823_exalted_one_who_shatters_the_limit::Q10823ExaltedOneWhoShattersTheLimit),
        Arc::new(q10824_confronting_the_greatest_danger::Q10824ConfrontingTheGreatestDanger),
        Arc::new(q10825_for_victory::Q10825ForVictory),
        Arc::new(q10826_luck_befitting_of_the_status::Q10826LuckBefittingOfTheStatus),
        Arc::new(q10827_step_up_to_lead::Q10827StepUpToLead),
        Arc::new(q10829_in_search_of_the_cause::Q10829InSearchOfTheCause),
        Arc::new(q10830_the_lost_garden_of_spirits::Q10830TheLostGardenOfSpirits),
        Arc::new(q10831_unbelievable_sight::Q10831UnbelievableSight),
        Arc::new(q10832_energy_of_sadness_and_anger::Q10832EnergyOfSadnessAndAnger),
        Arc::new(q10833_put_the_queen_of_spirits_to_sleep::Q10833PutTheQueenOfSpiritsToSleep),
        Arc::new(q10836_disappeared_clan_member::Q10836DisappearedClanMember),
        Arc::new(q10837_looking_for_the_blackbird_clan_member::Q10837LookingForTheBlackbirdClanMember),
        Arc::new(q10838_the_reason_for_not_being_able_to_get_out::Q10838TheReasonForNotBeingAbleToGetOut),
        Arc::new(q10839_blackbirds_name_value::Q10839BlackbirdsNameValue),
        Arc::new(q10840_time_to_recover::Q10840TimeToRecover),
        Arc::new(q10841_deep_inside_atelia_fortress::Q10841DeepInsideAteliaFortress),
        Arc::new(q10843_anomaly_in_the_enchanted_valley::Q10843AnomalyInTheEnchantedValley),
        Arc::new(q10844_bloody_battle_seizing_supplies::Q10844BloodyBattleSeizingSupplies),
        Arc::new(q10845_bloody_battle_rescue_the_smiths::Q10845BloodyBattleRescueTheSmiths),
        Arc::new(q10846_bloody_battle_meeting_the_commander::Q10846BloodyBattleMeetingTheCommander),
        Arc::new(q10848_trials_before_the_battle::Q10848TrialsBeforeTheBattle),
        Arc::new(q10849_trials_for_adaptation::Q10849TrialsForAdaptation),
        Arc::new(q10851_elven_botany::Q10851ElvenBotany),
        Arc::new(q10852_the_mother_tree_revival_project::Q10852TheMotherTreeRevivalProject),
        Arc::new(q10853_to_weaken_the_giants::Q10853ToWeakenTheGiants),
        Arc::new(q10854_to_seize_the_fortress::Q10854ToSeizeTheFortress),
        Arc::new(q10856_superion_appears::Q10856SuperionAppears),
        Arc::new(q10857_secret_teleport::Q10857SecretTeleport),
        Arc::new(q10858_queen_ramona_controller_of_the_vessel::Q10858QueenRamonaControllerOfTheVessel),
        Arc::new(q10859_own_the_earth_and_the_heavens::Q10859OwnTheEarthAndTheHeavens),
        Arc::new(q10873_exalted_reaching_another_level::Q10873ExaltedReachingAnotherLevel),
        Arc::new(q10874_against_the_new_enemy::Q10874AgainstTheNewEnemy),
        Arc::new(q10875_for_reputation::Q10875ForReputation),
        Arc::new(q10876_leaders_grace::Q10876LeadersGrace),
        Arc::new(q10877_break_through_crisis::Q10877BreakThroughCrisis),
        Arc::new(q10879_exalted_guide_to_power::Q10879ExaltedGuideToPower),
        Arc::new(q10880_the_last_one_standing::Q10880TheLastOneStanding),
        Arc::new(q10881_for_the_pride::Q10881ForThePride),
        Arc::new(q10882_victory_collection::Q10882VictoryCollection),
        Arc::new(q10883_immortal_honor::Q10883ImmortalHonor),
        Arc::new(evas_hidden_space::EvasHiddenSpace),
        Arc::new(advent_of_delusion::AdventOfDelusion),
        Arc::new(kartia_incarnations::Q00494),
        Arc::new(kartia_incarnations::Q00495),
        Arc::new(kartia_incarnations::Q00496),
        Arc::new(kartia_incarnations::Q00497),
        Arc::new(kartia_incarnations::Q00498),
        Arc::new(kartia_incarnations::Q00499),
        Arc::new(kartias_labyrinth::KartiasLabyrinth),
        Arc::new(kartia_helpers::KartiaHelpers),
        Arc::new(kartia_missions::Q00564),
        Arc::new(kartia_missions::Q00570),
        Arc::new(isle_of_souls_dailies::Q00587MoreAggressiveOperation),
        Arc::new(isle_of_souls_dailies::Q00588HeadOnCrash),
        Arc::new(isle_of_souls_dailies::Q00752UncoverTheSecret),
        Arc::new(isle_of_souls_dailies::Q00753ReactingToACrisis),
        Arc::new(isle_of_souls_missions::Q00567),
        Arc::new(isle_of_souls_missions::Q00568),
        Arc::new(seal_of_shilen_missions::Q00493KickingOutUnwelcomeGuests),
        Arc::new(seal_of_shilen_missions::Q00569BasicMissionSealOfShilen),
        Arc::new(q10385_red_thread_of_fate::Q10385RedThreadOfFate),
        Arc::new(q10386_mysterious_journey::Q10386MysteriousJourney),
        Arc::new(
            q10472_winds_of_fate_encroaching_shadows::Q10472WindsOfFateEncroachingShadows,
        ),
        Arc::new(q10387_soulless_one::Q10387SoullessOne),
        Arc::new(q00466_placing_my_small_power::Q00466PlacingMySmallPower),
        Arc::new(q10301_shadow_of_terror_blackish_red_fog::Q10301ShadowOfTerrorBlackishRedFog),
        Arc::new(q10302_unsettling_shadow_and_rumors::Q10302UnsettlingShadowAndRumors),
        Arc::new(q10303_crossroads_between_light_and_darkness::Q10303CrossroadsBetweenLightAndDarkness),
        Arc::new(q10304_for_forgotten_heroes::Q10304ForForgottenHeroes),
        Arc::new(q10305_unstoppable_futile_efforts::Q10305UnstoppableFutileEfforts),
        Arc::new(q10306_the_corrupted_leader::Q10306TheCorruptedLeader),
        Arc::new(q10307_the_corrupted_leader_his_truth::Q10307TheCorruptedLeaderHisTruth),
        Arc::new(q10310_twisted_creation_tree::Q10310TwistedCreationTree),
        Arc::new(q10311_peaceful_days_are_over::Q10311PeacefulDaysAreOver),
        Arc::new(q10312_abandoned_gods_creature::Q10312AbandonedGodsCreature),
        Arc::new(garden_of_genesis_dailies::Q00468),
        Arc::new(garden_of_genesis_dailies::Q00469),
        Arc::new(q00462_stuffed_ancient_heroes::Q00462StuffedAncientHeroes),
        Arc::new(q00465_we_are_friends::Q00465WeAreFriends),
        Arc::new(q00749_ties_with_the_guardians::Q00749TiesWithTheGuardians),
        Arc::new(q10315_to_the_prison_of_darkness::Q10315ToThePrisonOfDarkness),
        Arc::new(q10316_undecaying_memory_of_the_past::Q10316UndecayingMemoryOfThePast),
        Arc::new(q10317_orbis_witch::Q10317OrbisWitch),
        Arc::new(q10318_decaying_darkness::Q10318DecayingDarkness),
        // Garden of Genesis and Fairy Settlement bosses (R18, R19).
        Arc::new(apherus::Apherus),
        Arc::new(apherus::ApherusLookout),
        Arc::new(kimerian::KimerianCommon),
        Arc::new(prison_of_darkness::PrisonOfDarkness),
        Arc::new(spezion_cannons::Cannon),
        Arc::new(spezion_cannons::PresentSpezion),
        Arc::new(nornils_garden::NornilsGarden),
        Arc::new(fortuna::Fortuna),
        Arc::new(guillotine_fortress::GuillotineFortress),
        Arc::new(guillotine_fortress::Spirit),
        Arc::new(q00751_liberating_the_spirits::Q00751LiberatingTheSpirits),
        Arc::new(q10377_the_invaded_execution_grounds::Q10377TheInvadedExecutionGrounds),
        Arc::new(q10378_weeding_work::Q10378WeedingWork),
        Arc::new(endrigos_hunts::Q10379),
        Arc::new(endrigos_hunts::Q10380),
        Arc::new(q10560_way_of_wandering_knight::Q10560WayOfWanderingKnight),
        Arc::new(q10561_across_the_death_line::Q10561AcrossTheDeathLine),
        Arc::new(q10562_take_up_arms::Q10562TakeUpArms),
        Arc::new(herphahs_last_lessons::Q10563),
        Arc::new(herphahs_last_lessons::Q10564),
        Arc::new(herphahs_last_lessons::Q10565),
        Arc::new(q10566_best_choice::Q10566BestChoice),
        Arc::new(best_choice_missions::Q10575),
        Arc::new(best_choice_missions::Q10576),
        Arc::new(best_choice_missions::Q10577),
        Arc::new(best_choice_missions::Q10578),
        Arc::new(best_choice_missions::Q10579),
        Arc::new(isle_of_souls_missions::Q10567),
        Arc::new(q10571_strategic_reconciliation::Q10571StrategicReconciliation),
        Arc::new(q10594_fergasons_scheme::Q10594FergasonsScheme),
        Arc::new(ruine::Ruine),
        Arc::new(q10381_to_the_seed_of_hellfire::Q10381ToTheSeedOfHellfire),
        Arc::new(q10382_day_of_liberation::Q10382DayOfLiberation),
        Arc::new(q10383_fergasons_offer::Q10383FergasonsOffer),
        Arc::new(q10384_an_audience_with_tauti::Q10384AnAudienceWithTauti),
        Arc::new(tauti_warzone::TautiWarzone),
        Arc::new(q00754_assisting_the_rebel_forces::Q00754AssistingTheRebelForces),
        Arc::new(q00755_in_need_of_petras::Q00755InNeedOfPetras),
        Arc::new(q00756_top_quality_petra::Q00756TopQualityPetra),
        Arc::new(q00782_utilize_the_darkness_seed_of_hellfire::Q00782UtilizeTheDarknessSeedOfHellfire),
        Arc::new(q10705_bottle_of_tautis_soul::Q10705BottleOfTautisSoul),
        Arc::new(q10351_owner_of_hall::Q10351OwnerOfHall),
        Arc::new(q10354_resurrected_owner_of_hall::Q10354ResurrectedOwnerOfHall),
        Arc::new(q10704_bottle_of_octavis_soul::Q10704BottleOfOctavisSoul),
        Arc::new(octavis_warzone::OctavisWarzone),
        Arc::new(octavis_warzone::Lydia),
        Arc::new(q00149_primal_mother_istina::Q00149PrimalMotherIstina),
        Arc::new(q00150_extreme_challenge_primal_mother_resurrected::Q00150ExtremeChallengePrimalMotherResurrected),
        Arc::new(q10703_bottle_of_istinas_soul::Q10703BottleOfIstinasSoul),
        Arc::new(istina_cavern::IstinaCavern),
        Arc::new(istina_cavern::Rumiese),
        Arc::new(q00459_the_villain_of_the_underground_mine_teredor::Q00459TheVillainOfTheUndergroundMineTeredor),
        Arc::new(q00460_precious_research_material::Q00460PreciousResearchMaterial),
        Arc::new(teredor_warzone::TeredorWarzone),
        // 759 counts who is in the cave before the raid is moved about.
        Arc::new(q00759_the_dwarven_nightmare_continues::Q00759TheDwarvenNightmareContinues),
        Arc::new(trasken::Trasken),
        Arc::new(trasken::Daichir),
        Arc::new(lindvior::Lindvior),
        Arc::new(lindvior::KatoSicanus),
        Arc::new(lindvior::LindviorHerald),
        Arc::new(lindvior::Vortex),
        Arc::new(helios::Helios),
        Arc::new(helios::Kekropus),
        Arc::new(ramona::Ramona),
        Arc::new(anais::Anais),
        Arc::new(queen_shyeed::QueenShyeed),
        // The Pailakas (R17).
        Arc::new(pailaka_song_of_ice_and_fire::PailakaSongOfIceAndFire),
        Arc::new(pailaka_devils_legacy::PailakaDevilsLegacy),
        Arc::new(pailaka_injured_dragon::PailakaInjuredDragon),
        Arc::new(pailaka_rune_castle::PailakaRuneCastle),
        Arc::new(kelbim::Kelbim),
        Arc::new(anakim_and_lilith::Necropolis::anakim()),
        Arc::new(anakim_and_lilith::Necropolis::lilith()),
        Arc::new(beleth::Beleth),
        // 777 counts who is in reach of Tiat before her fortress is emptied.
        Arc::new(q00777_slay_dark_lord_tiat::Q00777SlayDarkLordTiat),
        Arc::new(q00779_utilize_the_darkness_seed_of_destruction::Q00779UtilizeTheDarknessSeedOfDestruction),
        Arc::new(seed_of_destruction::SeedOfDestruction),
        Arc::new(energy_seeds::EnergySeeds),
        Arc::new(cavern_of_the_pirate_captain::CavernOfThePirateCaptain),
        Arc::new(beleth::Wormhole),
        Arc::new(balok_warzone::BalokWarzone),
        Arc::new(baylor_warzone::BaylorWarzone),
        Arc::new(q00180_infernal_flames_burning_in_crystal_prison::Q00180InfernalFlamesBurningInCrystalPrison),
        Arc::new(q10455_elikias_letter::Q10455ElikiasLetter),
        Arc::new(q10459_a_sick_ambition::Q10459ASickAmbition),
        Arc::new(q00643_rise_and_fall_of_the_elroki_tribe::Q00643RiseAndFallOfTheElrokiTribe),
        Arc::new(q00111_elrokian_hunters_proof::Q00111ElrokianHuntersProof),
        Arc::new(q00344_1000_years_the_end_of_lamentation::Q003441000YearsTheEndOfLamentation),
        Arc::new(q00420_little_wing::Q00420LittleWing),
        Arc::new(q00421_little_wings_big_adventure::Q00421LittleWingsBigAdventure),
        Arc::new(q00662_a_game_of_cards::Q00662AGameOfCards),
        Arc::new(alliance_master::AllianceMaster),
        Arc::new(clan_master::ClanMaster),
        Arc::new(class_transfer_talk::ClassTransferTalk),
        Arc::new(kamaloka::Kamaloka),
        Arc::new(alexandria::Alexandria),
        Arc::new(belas::Belas),
        Arc::new(celestiel::Celestiel),
        Arc::new(cerenas::Cerenas),
        Arc::new(dinford::Dinford),
        Arc::new(fioren::Fioren),
        Arc::new(merlot::Merlot),
        Arc::new(statues::Statues),
        Arc::new(zenya::Zenya),
        Arc::new(proof_of_courage::ProofOfCourage),
        Arc::new(proof_of_courage::ProofOfJustice),
        Arc::new(tutorial::Tutorial),
        Arc::new(q10331_start_of_fate::Q10331StartOfFate),
        Arc::new(q10332_tough_road::Q10332ToughRoad),
        Arc::new(q10333_disappeared_sakum::Q10333DisappearedSakum),
        Arc::new(q10334_reporting_the_status_of_the_windmill_hill::Q10334ReportingTheStatusOfTheWindmillHill),
        Arc::new(q10335_request_to_find_sakum::Q10335RequestToFindSakum),
        Arc::new(q10336_divided_sakum_kanilov::Q10336DividedSakumKanilov),
        Arc::new(q10337_sakums_impact::Q10337SakumsImpact),
        Arc::new(q10358_divided_sakum_poslof::Q10358DividedSakumPoslof),
        Arc::new(q10359_traces_of_evil::Q10359TracesOfEvil),
        Arc::new(q10390_kekropus_letter::Q10390KekropusLetter),
        Arc::new(q10391_a_suspicious_helper::Q10391ASuspiciousHelper),
        Arc::new(q10392_failure_and_its_consequences::Q10392FailureAndItsConsequences),
        Arc::new(q10393_kekropus_letter_a_clue_completed::Q10393KekropusLetterAClueCompleted),
        Arc::new(q10394_mutual_benefit::Q10394MutualBenefit),
        Arc::new(q10395_not_a_traitor::Q10395NotATraitor),
        Arc::new(q10460_return_of_the_alligator_hunter::Q10460ReturnOfTheAlligatorHunter),
        Arc::new(labyrinth_of_belis::LabyrinthOfBelis),
        Arc::new(q10320_lets_go_to_the_central_square::Q10320LetsGoToTheCentralSquare),
        Arc::new(q10321_qualifications_of_the_seeker::Q10321QualificationsOfTheSeeker),
        Arc::new(q10541_train_like_the_real_thing::Q10541TrainLikeTheRealThing),
        Arc::new(q10542_searching_for_new_power::Q10542SearchingForNewPower),
        Arc::new(q10543_shedding_weight::Q10543SheddingWeight),
        Arc::new(q10544_seeker_supplies::Q10544SeekerSupplies),
        Arc::new(museum_dungeon::MuseumDungeon),
        Arc::new(pantheon::Pantheon),
        Arc::new(delusion_teleport::DelusionTeleport),
        Arc::new(teleport_to_fantasy::TeleportToFantasy),
        Arc::new(teleport_to_underground_coliseum::TeleportToUndergroundColiseum),
        Arc::new(aden_reconstructor_manager::AdenReconstructorManager),
        Arc::new(proclaimer::Proclaimer),
        Arc::new(black_marketeer_of_mammon::BlackMarketeerOfMammon),
        Arc::new(nornil_teleport_device::NornilTeleportDevice),
        Arc::new(star_stones::StarStones),
        Arc::new(clan_trader::ClanTrader),
        Arc::new(fame_manager::FameManager),
        Arc::new(servitor_npcs::ClanFlag),
        Arc::new(servitor_npcs::GateOfUnlimitedSummoning),
        Arc::new(servitor_npcs::TreeOfLife),
        Arc::new(servitor_npcs::DivineBeast),
        Arc::new(combat_npcs::AltarOfEvil),
        Arc::new(combat_npcs::SummonPc),
        Arc::new(combat_npcs::CrimsonHatuOtis),
        Arc::new(combat_npcs::PrisonGuards),
        Arc::new(manor_manager::ManorManager),
        Arc::new(name_change_ticket::NameChangeTicket),
        Arc::new(warrior_fishing_block::WarriorFishingBlock),
        Arc::new(hermuncus_minion::HermuncusMinion),
        Arc::new(weaver_olf::WeaverOlf),
        Arc::new(tersis_herald::TersisHerald),
        Arc::new(provisional_halls::ProvisionalHalls),
        Arc::new(adventure_guildsman::AdventureGuildsman),
        Arc::new(npc_buffers::NpcBuffers),
        Arc::new(minigame::Minigame),
        Arc::new(la_vie_en_rose::LaVieEnRose),
        Arc::new(raina::Raina),
        Arc::new(hardin::Hardin),
        Arc::new(adventurers_guide::AdventurersGuide),
        Arc::new(black_judge::BlackJudge),
        Arc::new(mentor_guide::MentorGuide),
        Arc::new(trandon::Trandon),
        Arc::new(monk_of_chaos::MonkOfChaos),
        Arc::new(avant_garde::AvantGarde),
        Arc::new(seasonal_events::CharacterBirthday),
        Arc::new(seasonal_events::DandysDragonWeapons),
        Arc::new(seasonal_events::EventShrines),
        Arc::new(seasonal_events::FreyaCelebration),
        Arc::new(seasonal_events::HappyHours),
        Arc::new(seasonal_events::HuntForSanta),
        Arc::new(seasonal_events::Jayce),
        Arc::new(seasonal_events::LoversJubilee),
        Arc::new(seasonal_events::RudolphsBlessing),
        Arc::new(saving_santa::SavingSanta),
        Arc::new(alchemist_manager::AlchemistManager),
        Arc::new(healer_trainer::HealerTrainer),
        Arc::new(toyron::Toyron),
        Arc::new(talking_island_folk::TalkingIslandFolk),
        Arc::new(talking_island_folk::Milia),
        Arc::new(talking_island_folk::Apprentice),
        Arc::new(talking_island_folk::GiantSoldiers),
        Arc::new(talking_island_folk::Hadel),
        Arc::new(area_monsters::AreaMonsters),
        Arc::new(area_scenes::AreaScenes),
        Arc::new(area_scenes::ZealotOfShilen),
        Arc::new(area_scenes::LindviorScene),
        Arc::new(arcan_city::AncientArcanCity),
        Arc::new(limit_barrier::LimitBarrier),
        Arc::new(limit_barrier::SeeThroughSilentMove),
        Arc::new(siege_guards::SiegeGuards),
        Arc::new(area_scenes::GardenOfSpirits),
        Arc::new(seed_of_annihilation::SeedOfAnnihilation),
        Arc::new(seed_of_annihilation::Nemo),
        Arc::new(seed_of_annihilation::Maguen),
        Arc::new(enchanted_megaliths::EnchantedMegaliths),
        Arc::new(atelia_manager::AteliaManager),
        Arc::new(fantasy_isle::Parade),
        Arc::new(fantasy_isle::TalentShow),
        Arc::new(venom::Venom),
        Arc::new(krateis_cube::KrateisCube),
        Arc::new(dark_water_dragon::DarkWaterDragon),
        Arc::new(succubi::BloodySuccubus),
        Arc::new(baby_pets::ImprovedBabyPets),
        Arc::new(nerva_prison::Kaysen),
        Arc::new(nerva_prison::NervasTemporaryPrison),
        Arc::new(orc_outposts::KETRA),
        Arc::new(orc_outposts::VARKA),
        Arc::new(sel_mahum::SelMahum),
        Arc::new(wild_areas::WildAreas),
        Arc::new(harnak_ruins::HarnakUndergroundRuinsZone),
        Arc::new(harnak_ruins::HurnakMobMsg),
        Arc::new(q10330_to_the_ruins_of_ye_sagira::Q10330ToTheRuinsOfYeSagira),
        Arc::new(q10362_certification_of_the_seeker::Q10362CertificationOfTheSeeker),
        Arc::new(q10363_request_of_the_seeker::Q10363RequestOfTheSeeker),
        Arc::new(q10364_obligations_of_the_seeker::Q10364ObligationsOfTheSeeker),
        Arc::new(q10365_for_the_searchdog_king::Q10365ForTheSearchdogKing),
        Arc::new(q10366_report_on_the_situation_at_the_ruins::Q10366ReportOnTheSituationAtTheRuins),
        Arc::new(ye_segira_teleport_device::YeSegiraTeleportDevice),
        Arc::new(q10732_a_foreign_land::Q10732AForeignLand),
        Arc::new(q10733_the_test_for_survival::Q10733TheTestForSurvival),
        Arc::new(q10734_do_or_die::Q10734DoOrDie),
        Arc::new(q10735_a_special_power::Q10735),
        Arc::new(q10735_a_special_power::Q10736),
        Arc::new(faeron_training_grounds::FAERON_TRAINING_GROUNDS_1),
        Arc::new(faeron_training_grounds::FAERON_TRAINING_GROUNDS_2),
        Arc::new(q10737_grakons_warehouse::Q10737GrakonsWarehouse),
        Arc::new(q10738_an_inner_beauty::Q10738AnInnerBeauty),
        Arc::new(q10739_supply_and_demand::Q10739SupplyAndDemand),
        Arc::new(remembrance_tower::RemembranceTower),
        Arc::new(q10740_never_forget::Q10740NeverForget),
        Arc::new(q10741_a_draught_for_the_cold::Q10741ADraughtForTheCold),
        Arc::new(q10742_a_furry_friend::Q10742AFurryFriend),
        Arc::new(q10743_strange_fungus::Q10743StrangeFungus),
        Arc::new(q10744_stronger_than_steel::Q10744StrongerThanSteel),
        Arc::new(q10745_the_secret_ingredients::Q10745TheSecretIngredients),
        Arc::new(karaphon_habitat::KaraphonHabitat),
        Arc::new(q10746_see_the_world::Q10746SeeTheWorld),
        Arc::new(q10360_certification_of_fate::Q10360CertificationOfFate),
        Arc::new(third_class_transfer_quest::HUMANS_FATE),
        Arc::new(third_class_transfer_quest::ELVEN_FATE),
        Arc::new(third_class_transfer_quest::DARK_ELFS_FATE),
        Arc::new(third_class_transfer_quest::ORCS_FATE),
        Arc::new(third_class_transfer_quest::DWARFS_FATE),
        Arc::new(third_class_transfer_quest::KAMAELS_FATE),
        Arc::new(evil_incubator::EvilIncubator),
        Arc::new(q10338_seize_your_destiny::Q10338SeizeYourDestiny),
        Arc::new(harnak_underground_ruins::HarnakUndergroundRuins),
        Arc::new(cruma_alarm::CrumaAlarm),
        Arc::new(awakening_master::AwakeningMaster),
        // Salvation S8 — the Ertheia class transfers and their instances.
        Arc::new(q10751_winds_of_fate_encounters::Q10751WindsOfFateEncounters),
        Arc::new(mysterious_wizard::MysteriousWizard),
        Arc::new(handys_block_checker::HandysBlockChecker),
        Arc::new(air_ship_gludio_gracia::AirShipGludioGracia),
        Arc::new(air_ship_controller::AirShipController(0)),
        Arc::new(air_ship_controller::AirShipController(1)),
        Arc::new(air_ship_controller::AirShipController(2)),
        Arc::new(air_ship_controller::AirShipController(3)),
        Arc::new(lekon::Lekon),
        Arc::new(nottingale::Nottingale),
        Arc::new(q10752_winds_of_fate_a_promise::Q10752WindsOfFateAPromise),
        Arc::new(fortress_of_the_dead::FortressOfTheDead),
        Arc::new(q10753_winds_of_fate_choices::Q10753WindsOfFateChoices),
        Arc::new(q10755_letters_from_the_queen_windy_hill::Q10755LettersFromTheQueenWindyHill),
        Arc::new(q10756_an_interdimensional_draft::Q10756AnInterdimensionalDraft),
        Arc::new(q10757_quieting_the_storm::Q10757QuietingTheStorm),
        Arc::new(q10758_the_oath_of_the_wind::Q10758TheOathOfTheWind),
        Arc::new(q10760_letters_from_the_queen_orc_barracks::Q10760LettersFromTheQueenOrcBarracks),
        Arc::new(q10761_an_orc_in_love::Q10761AnOrcInLove),
        Arc::new(q10762_marionette_spirit::Q10762MarionetteSpirit),
        Arc::new(q10763_terrifying_chertuba::Q10763TerrifyingChertuba),
        Arc::new(q10764_free_spirit::Q10764FreeSpirit),
        Arc::new(q10769_letters_from_the_queen_cruma_tower_part1::Q10769LettersFromTheQueenCrumaTowerPart1),
        Arc::new(q10770_in_search_of_the_grail::Q10770InSearchOfTheGrail),
        Arc::new(q10771_volatile_power::Q10771VolatilePower),
        Arc::new(q10772_reports_from_cruma_tower_part1::Q10772ReportsFromCrumaTowerPart1),
        Arc::new(q10774_letters_from_the_queen_cruma_tower_part2::Q10774LettersFromTheQueenCrumaTowerPart2),
        Arc::new(q10775_in_search_of_an_ancient_giant::Q10775InSearchOfAnAncientGiant),
        Arc::new(q10776_the_wrath_of_the_giants::Q10776TheWrathOfTheGiants),
        Arc::new(q10777_reports_from_cruma_tower_part2::Q10777ReportsFromCrumaTowerPart2),
        Arc::new(q00744_the_alligator_hunter_returns::Q00744TheAlligatorHunterReturns),
        Arc::new(chamber_of_prophecies::ChamberOfProphecies),
        Arc::new(wyvern_manager::WyvernManager),
        Arc::new(oly_buffer::OlyBuffer),
        Arc::new(oly_manager::OlyManager),
        Arc::new(monument_of_heroes::MonumentOfHeroes),
        Arc::new(nobless_master::NoblessMaster),
        Arc::new(dimensional_merchant::DimensionalMerchant),
        Arc::new(shadow_weapons::ShadowWeapons),
        Arc::new(teleport_to_race_track::TeleportToRaceTrack),
        Arc::new(antharas_heart::AntharasHeart),
        Arc::new(last_imperial_tomb::LastImperialTomb),
        Arc::new(sailren_altar::SailrenAltar),
        Arc::new(baium::Baium),
        Arc::new(castle_chamberlain::CastleChamberlain),
        Arc::new(clan_hall_auctioneer::ClanHallAuctioneer),
        Arc::new(clan_hall_door_manager::ClanHallDoorManager),
        Arc::new(clan_hall_manager::ClanHallManager),
        Arc::new(valakas_teleporters::ValakasTeleporters),
        Arc::new(teleport_with_charm::TeleportWithCharm),
        Arc::new(tvt::Tvt),
        // ai/areas — slice 1: talk/teleporter NPCs.
        Arc::new(elroki_teleporters::ElrokiTeleporters),
        Arc::new(pagan_teleporters::PaganTeleporters),
        Arc::new(tunatun::Tunatun),
        // ai/areas — slice 2: the small combat scripts.
        Arc::new(frozen_labyrinth::FrozenLabyrinth),
        Arc::new(pagan_keys::PaganKeys),
        Arc::new(hot_springs::HotSprings),
        Arc::new(plains_of_dion::PlainsOfDion),
        // ai/areas — slice 3: Den of Evil's Ragna Orcs (the zone's own
        // Kasha-eye script is @Disabled on this dist with no eye spawns).
        Arc::new(den_of_evil::RagnaOrcLeaders),
        Arc::new(den_of_evil::FrightenedRagnaOrc),
        // ai/areas — slice 4: the allied-tribe service NPCs (mirror pair).
        // ai/areas — slice 5.
        Arc::new(forge_of_the_gods::ForgeOfTheGods),
        // ai/areas — slice 6: the Beast Farm feeding chain (BeastFarm.java's
        // Gracia revamp NPCs never spawn on this dist — dead content).
        Arc::new(beast_farm::BeastFarm),
        // ai/areas — slice 7: Primeval Isle (MonasteryOfSilence.java is dead
        // content on this dist — none of its Gracia-era NPCs spawn).
        Arc::new(primeval_isle::PrimevalIsle),
        // ai/areas — slice 8: the Four Sepulchers party dungeon.
        Arc::new(four_sepulchers::FourSepulchers),
        Arc::new(four_sepulchers::FourSepulchersBosses),
        // ai/others — slice 1: the three wandering Mammon merchants (their
        // 30-minute relocation beat lives in `game_loop::area_npcs`).
        Arc::new(mammons::Mammons),
        // ai/others — slice 2: the castle staff and the side banner.
        Arc::new(castle_services::CastleSideEffect),
        Arc::new(castle_services::CastleBlacksmith),
        Arc::new(castle_services::CastleWarehouse),
        Arc::new(castle_services::CastleMercenaryManager),
        Arc::new(castle_services::CastleDoorManager),
        Arc::new(castle_services::CastleSiegeManager),
        Arc::new(castle_services::CastleTeleporter),
        Arc::new(castle_services::CastleCourtMagician),
        Arc::new(fortress_services::FortressSiegeManager),
        Arc::new(fortress_services::FortressArcherCaptain),
        Arc::new(fortress_services::SupportUnitCaptain),
        Arc::new(fortress_services::CastleAmbassador),
        Arc::new(fortress_services::Ballista),
        // ai/others — slice 3: the small combat behaviours.
        Arc::new(mob_behaviours::PolymorphingOnAttack),
        Arc::new(mob_behaviours::PolymorphingAngel),
        Arc::new(mob_behaviours::TimakOrcTroopLeader),
        Arc::new(mob_behaviours::FleeMonsters),
        Arc::new(mob_behaviours::FairyTrees),
        Arc::new(mob_behaviours::NonLethalableNpcs),
        // ai/others — slice 5: the talk/utility tail.
        Arc::new(misc_npcs::ArenaManager),
        Arc::new(misc_npcs::ToIVortex),
        Arc::new(misc_npcs::SymbolMaker),
        Arc::new(misc_npcs::RandomWalkingGuards),
        // ai/others — the Royal Training Camp recruiter (R11).
        Arc::new(training_camp::TrainingCamp),
    ];
    for npc in area_npcs::AREA_NPCS {
        scripts.push(Arc::new(npc));
    }
    for event in seasonal_events::TOWN_EVENTS {
        scripts.push(Arc::new(event));
    }
    QuestRegistry::new(scripts)
}
