//! Game-loop integration tests. Shared fixtures/helpers live here; the
//! `#[test]` cases are split into topical submodules that `use super::*`.

use super::client::dispatch::*;
use super::client::lobby::*;
use super::client::lobby::{create::*, delete::*, enter_world::*, select::*};
use super::combat::handle_attack_request;
use super::combat::target::attackable::is_auto_attackable;
use super::combat::target::npc_chat::{interact_with_npc, show_chat_window};
use super::combat::target::*;
use super::net::*;
use super::skills::acquire::handle_request_acquire_skill;
use super::skills::cast::*;
use super::skills::*;
use super::space::position::*;
use super::space::position::{move_to::*, requests::*};
use crate::game_loop;
use crate::game_loop::character::inventory;
use crate::game_loop::combat::death::handle_request_restart_point;
use crate::game_loop::npc::ai;
use crate::game_loop::session;
use crate::game_loop::session::{ClientSession, Session};
use crate::game_loop::skills::skill_by_id;
use crate::game_loop::space::visibility;
use crate::game_loop::space::zones;
use crate::game_loop::tasks::apply_due_tasks;
use crate::game_loop::world::World;
use crate::game_loop::{combat, items};
use commons::network::PacketWriter;
use data::model;
use data::model::char_data::CharData;
use data::model::char_data::FriendInfo;
use data::model::clan::Clan;
use data::model::components::combat::{Casting, Intent, TargetRef};
use data::model::components::player::{AdminFlags, LastFolkNpc};
use data::model::components::player::{Macros, Shortcuts};
use data::model::components::skills::{Buffs, Reuses, SkillBook};
use data::model::components::social::Friends;
use data::model::components::social::{PartyRef, PendingRequest};
use data::model::components::space::{ClientPos, Movement, Position};
use data::model::components::stats::{CombatStats, PlayerVitals, Speeds, Vitals};
use data::model::formulas;
use data::model::inventory::Inventory;
use data::model::npc::{AggroList, NpcAi, NpcIntention};
use data::model::party::LootRule;
use data::model::shortcut::{Macro, MacroCmd, MacroType, Shortcut, ShortcutType};
use data::model::skill::Skill;
use data::model::skill::target::{AffectObject, AffectScope, OperateType, TargetType};
use data::model::stats::Stat;
use data::model::{Player, PlayerData};
use data::spawn_data::{NpcSpawnDef, SpawnGroup, SpawnTemplate, Territory};
use data::{GameData, MultisellData};
use db::DbEvent;
use geo::worker::PathRequest;
use network::client_packets::{self as cp, opcodes as cop};
use network::loginlink::LoginLinkCommand;
use network::loginlink::SessionKey;
use network::server_packets;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

mod ability_tests;
mod abnormal_tests;
mod abnormal_time_change_tests;
mod absorb_damage_tests;
mod admin_audit_tests;
mod admin_tests;
mod affect_tests;
mod ai_others_tests;
mod airship_tests;
mod alchemy_tests;
mod alligator_island_tests;
mod alter_skill_tests;
mod anais_and_shyeed_tests;
mod anakim_and_lilith_tests;
mod antharas_tests;
mod area_scripts_tests;
mod arena_event_tests;
mod armor_set_tests;
mod attribute_tests;
mod augment_skill_tests;
mod auth_guard_tests;
mod auto_play_tests;
mod auto_potions_tests;
mod awakening_tests;
mod baby_pets_tests;
mod baium_tests;
mod balok_tests;
mod balthus_knights_tests;
mod basic_property_tests;
mod baylor_tests;
mod beleth_tests;
mod best_choice_tests;
mod block_checker_tests;
mod block_list_tests;
mod boats_tests;
mod bookmark_tests;
mod boss_respawn_tests;
mod boss_zone_tests;
mod bot_report_tests;
mod breath_and_guide_tests;
mod bypass_verb_case_tests;
mod captcha_tests;
mod castle_treasury_tests;
mod cavern_of_the_pirate_captain_tests;
mod champion_tests;
mod change_body_tests;
mod character_config_tests;
mod chase_parity_tests;
mod chase_reaim_tests;
mod chat_guard_tests;
mod clan_airship_tests;
mod clan_hall_tests;
mod clans_tests;
mod client_requests_tests;
mod combat_tests;
mod command_channel_tests;
mod commission_tests;
mod community_board_tests;
mod compound_tests;
mod confuse_tests;
mod core_boss_tests;
mod crafting_tests;
mod crit_damage_tests;
mod crystal_caverns_tests;
mod crystallize_tests;
mod cubic_tests;
mod cursed_weapon_tests;
mod custom_loader_tests;
mod daily_tasks_tests;
mod damage_message_tests;
mod damage_share_tests;
mod damage_swamp_tests;
mod death_blow_teleport_tests;
mod death_buff_tests;
mod death_drop_tests;
mod defence_crit_tests;
mod dev_grid_config_tests;
mod dimension_tests;
mod dimensional_merchant_tests;
mod disarm_tests;
mod distrust_tests;
mod doppelganger_tests;
mod dragon_valley_tests;
mod drop_parity_tests;
mod duel_tests;
mod duelist_fury_tests;
mod effect_icon_packets_tests;
mod effect_level_tests;
mod effect_scope_tests;
mod effect_zone_tests;
mod embryo_bases_tests;
mod ensoul_tests;
mod equip_effect_tests;
mod ertheia_newbie_tests;
mod ertheia_tests;
mod ertheia_wind_tests;
mod exp_bonus_tests;
mod fairy_settlement_tests;
mod fairy_story_tests;
mod falling_tests;
mod fame_vitality_speed_save_hp_tests;
mod fear_tests;
mod feature_gate_tests;
mod fields_of_massacre_tests;
mod first_class_transfer_tests;
mod flood_tests;
mod forsaken_plains_tests;
mod fortress_tests;
mod fortuna_tests;
mod freya_line_tests;
mod friendly_npc_tests;
mod friends_and_titles_tests;
mod frintezza_tests;
mod frozen_labyrinth_tests;
mod geo_editor_tests;
mod geo_vertical_tests;
mod geometric_scope_tests;
mod global_aggro_tests;
mod gm_restriction_tests;
mod grand_boss_tests;
mod ground_channeling_tests;
mod ground_persistence_tests;
mod guard_aggro_tests;
mod guillotine_fortress_tests;
mod hardin_reva_tests;
mod hardin_tests;
mod helios_tests;
mod henna_tests;
mod hero_voice_tests;
mod herphah_lessons_tests;
mod hide_tests;
mod hunters_guild_tests;
mod hwid_tests;
mod instance_script_tests;
mod instance_tests;
mod instance_zone_config_tests;
mod isle_of_souls_tests;
mod istina_tests;
mod item_attribute_tests;
mod item_auction_tests;
mod item_condition_tests;
mod item_crash_tests;
mod item_link_tests;
mod item_lock_tests;
mod item_moving_tests;
mod items_tests;
mod kartia_tests;
mod kelbim_tests;
mod ketra_escape_scroll_tests;
mod kimerian_apherus_tests;
mod krasis_tests;
mod last_areas_tests;
mod last_gates_tests;
mod level_74_to_79_tests;
mod level_80_tests;
mod level_81_tests;
mod level_82_tests;
mod level_95_tests;
mod limit_mp_tests;
mod limit_skill_tests;
mod lindvior_tests;
mod live_gap_tests;
mod lobby_select_tests;
mod lobby_tests;
mod magic_dot_and_expertise_tests;
mod magic_resist_tests;
mod mail_tests;
mod mana_drain_tests;
mod mana_restore_tests;
mod manor_tests;
mod melee_variants_tests;
mod mentoring_tests;
mod mercenary_tests;
mod minion_tests;
mod misc_effect_tests;
mod misc_packets_tests;
mod misc_tests;
mod mob_leash_tests;
mod moderation_ip_tests;
mod modifier_parity_tests;
mod monastery_tests;
mod monitor_clients_tests;
mod monster_book_tests;
mod monster_race_tests;
mod move_type_tests;
mod movement_tests;
mod mystic_tavern_tests;
mod nikola_tests;
mod noble_tests;
mod nornils_garden_tests;
mod npc_arrival_tests;
mod npc_cast_tests;
mod npc_config_tests;
mod npc_regen_tests;
mod npc_tests;
mod observation_tests;
mod octavis_tests;
mod offline_trade_tests;
mod olympiad_match_tests;
mod olympiad_tests;
mod onhit_tests;
mod orbis_story_tests;
mod orfen_tests;
mod others_scripts_tests;
mod outer_fort_tests;
mod overhit_tests;
mod packet_gap_tests;
mod pailaka_tests;
mod panic_guard_tests;
mod party_chambers_tests;
mod party_room_tests;
mod past_instances_tests;
mod pc_cafe_tests;
mod penny_missions_tests;
mod periodic_tests;
mod petition_tests;
mod pk_karma_xp_reuse_tests;
mod player_actions_tests;
mod player_part1_tests;
mod player_part3_tests;
mod player_part4_tests;
mod potion_bonus_tests;
mod premium_rates_tests;
mod prison_of_darkness_tests;
mod private_store_setup_tests;
mod punishment_tests;
mod pvp_kill_tests;
mod queen_ant_tests;
mod quest_block_tests;
mod quest_config_tests;
mod quest_robot_tests;
mod quest_start_button_tests;
mod quests_tests;
mod raid_curse_tests;
mod raina_tests;
mod ramona_tests;
mod ranged_tests;
mod real_damage_tests;
mod reduce_current_hp_tests;
mod reflect_tests;
mod replace_skill_tests;
mod reported_position_tests;
mod request_kind_tests;
mod reset_and_vitality_effect_tests;
mod resist_and_hp_trigger_tests;
mod resist_death_fly_tests;
mod resist_tests;
mod resurrection_tests;
mod ride_effect_tests;
mod romp_wilbert_tests;
mod round10_click_tests;
mod round12_bypass_tests;
mod round12_clan_passive_tests;
mod round12_geo_tests;
mod round12_items_a_tests;
mod round12_items_b_tests;
mod round12_summon_effect_tests;
mod round13_net_b5_tests;
mod round13_npc_world_tests;
mod round13_skill_objects_tests;
mod round13_skill_tree_item_data_tests;
mod round13_stat_registry_tests;
mod round13_utility_effect_tests;
mod round14_automation_handlers_flood_tests;
mod round14_clan_admin_tests;
mod round14_npc_dialogs_messages_tests;
mod round14_pets_clans_daily_tests;
mod round14_summons_pets_tests;
mod round14_zones_world_tests;
mod round15_clan_recruit_pledge_v2_tests;
mod round15_lifecycle_vehicles_tests;
mod round15_party_window_rooms_tests;
mod round15_quest_api_tests;
mod round15_quest_runtime_instances_tests;
mod round15_residences_minigames_seasonal_tests;
mod round16_admin_services_tests;
mod round16_castles_forts_tests;
mod round16_cc_duels_side_systems_tests;
mod round16_clans_tests;
mod round16_skill_progression_windows_tests;
mod round16_vehicle_minigame_packets_tests;
mod round17_beauty_contacts_gm_packets_tests;
mod round17_economy_leftovers_tests;
mod round17_map_info_premium_packets_tests;
mod round17_player_holders_tests;
mod round17_vehicles_doors_misc_tests;
mod round18_admin_characters_tests;
mod round18_castle_fort_scripts_tests;
mod round18_class_skill_npcs_tests;
mod round18_kamaloka_kartia_tests;
mod round18_missing_scripts_tests;
mod round18_r18_bosses_seeds_tests;
mod round19_admin_stats_items_skills_tests;
mod round19_caverns_chambers_tests;
mod round19_late_areas_tests;
mod round19_outposts_wild_areas_tests;
mod round19_pailaka_seven_signs_tests;
mod round19_story_raid_instances_tests;
mod round20_admin_world_tests;
mod round20_balthus_knights_tests;
mod round20_dragon_valley_small_areas_tests;
mod round20_events_ceremony_of_chaos_tests;
mod round20_monsters_servitors_vehicles_tests;
mod round20_small_area_scripts_tests;
mod round20_talking_island_folk_tests;
mod round21_admin_bosses_events_quests_tests;
mod round21_admin_residences_clans_tests;
mod round21_shiftclick_user_actions_tests;
mod round21_voiced_commands_tests;
mod round22_quests_b10_mixed_leftovers_tests;
mod round22_quests_b11_balthus_tests;
mod round22_quests_b12_warp_embryo_tests;
mod round22_quests_b5_classic_chains_tests;
mod round22_quests_b6_penny_dailies_tests;
mod round22_quests_b7_hunters_guild_tests;
mod round22_quests_b8_seeds_tauti_tests;
mod round22_quests_b9_exalted_atelia_tests;
mod round23_backlog_admin_tests;
mod round23_backlog_bosses_tests;
mod round23_backlog_items_data_tests;
mod round23_backlog_net_a_tests;
mod round23_backlog_net_b_tests;
mod round23_backlog_npc_ai_tests;
mod round23_backlog_other_a_tests;
mod round23_backlog_other_b_tests;
mod round23_backlog_quests_tests;
mod round23_backlog_skills_tests;
mod round24_backlog_admin_tests;
mod round24_backlog_bosses_airship_tests;
mod round24_backlog_bosses_castle_tests;
mod round24_backlog_bosses_grand_boss_bookkeeping_tests;
mod round24_backlog_bosses_instance_templates_tests;
mod round24_backlog_bosses_tests;
mod round24_backlog_items_skills_tests;
mod round24_backlog_net_a_tests;
mod round24_backlog_net_b_tests;
mod round24_backlog_npc_ai_tests;
mod round24_backlog_other_a_tests;
mod round24_backlog_other_b_tests;
mod round24_backlog_quests_tests;
mod round25_backlog_admin_tests;
mod round25_backlog_bosses_tests;
mod round25_backlog_net_tests;
mod round25_backlog_npc_ai_tests;
mod round25_backlog_other_tests;
mod round25_backlog_quests_tests;
mod round25_backlog_skills_tests;
mod round26_backlog_admin_other_tests;
mod round26_backlog_movement_tests;
mod round26_backlog_skills_tests;
mod round26_backlog_world_tests;
mod round27_backlog_admin_tests;
mod round27_backlog_npc_combat_tests;
mod round27_backlog_world_net_tests;
mod round28_backlog_combat_tests;
mod round28_backlog_misc_tests;
mod round29_backlog_leftovers_tests;
mod round29_backlog_userinfo_tests;
mod round30_backlog_tail_tests;
mod round31_backlog_tail_tests;
mod round32_backlog_tail_tests;
mod round33_backlog_tail_tests;
mod round34_backlog_tail_tests;
mod round36_backlog_tail_tests;
mod round37_backlog_tail_tests;
mod round38_backlog_tail_tests;
mod round39_backlog_tail_tests;
mod round40_backlog_tail_tests;
mod round41_backlog_ai_tests;
mod round41_backlog_misc_tests;
mod round42_backlog_ai_tests;
mod round42_backlog_fake_tests;
mod round43_backlog_ai_tests;
mod round43_backlog_fake_tests;
mod round44_backlog_ai_tests;
mod round44_backlog_npc_tests;
mod round45_backlog_ai_tests;
mod round45_backlog_npc_tests;
mod round46_backlog_ai_tests;
mod round46_backlog_faction_tests;
mod round47_backlog_tail_tests;
mod round48_backlog_ai_tests;
mod round49_backlog_ai_tests;
mod round50_backlog_ai_tests;
mod round51_backlog_ai_tests;
mod round52_backlog_ai_tests;
mod round53_backlog_ai_tests;
mod round7_area_scripts_tests;
mod rune_tests;
mod sailren_tests;
mod sakum_tests;
mod sayune_tests;
mod script_event_guard_tests;
mod script_hook_tests;
mod sea_of_spores_tests;
mod seasonal_event_tests;
mod second_class_transfer_tests;
mod seed_of_destruction_tests;
mod seed_of_hellfire_tests;
mod sell_buffs_tests;
mod servitor_tests;
mod seven_signs_tests;
mod shadow_weapons_tests;
mod shift_click_tests;
mod shilens_breath_tests;
mod shop_stock_tests;
mod shortcuts_tests;
mod shuttle_tests;
mod siege_registration_tests;
mod siege_schedule_tests;
mod skill_check_tests;
mod skill_condition_narrow_tests;
mod skill_condition_tests;
mod skill_control_tests;
mod skill_enchant_tests;
mod skill_learn_npc_tests;
mod skill_rate_tests;
mod skill_shield_tests;
mod skills_tests;
mod small_area_scripts_tests;
mod snoop_tests;
mod social_requests_tests;
mod social_tests;
mod solinas_tomb_tests;
mod special_camera_tests;
mod spheric_barrier_tests;
mod starting_gear_tests;
mod stat_bonus_effect_tests;
mod stat_effect_parity_tests;
mod stat_up_tests;
mod stealth_tests;
mod subclass_tests;
mod summon_index_tests;
mod support_item_tests;
mod swamp_and_forest_tests;
mod sweeper_condition_tests;
mod symbol_tests;
mod synergy_tests;
mod take_break_tests;
mod talking_island_folk_tests;
mod talking_island_tests;
mod target_reconsider_tests;
mod tauti_tests;
mod teleport_cmds_tests;
mod teleport_to_summon_tests;
mod temple_fox_tests;
mod teredor_tests;
mod third_class_transfer_tests;
mod trade_request_tests;
mod training_camp_tests;
mod trait_damage_tests;
mod trap_tests;
mod trasken_tests;
mod trigger_damage_tests;
mod trigger_skill_tests;
mod tvt_tests;
mod two_handed_tests;
mod user_command_tests;
mod valakas_tests;
mod visibility_tests;
mod vitality_tests;
mod walker_tests;
mod wall_of_argos_tests;
mod water_tests;
mod weapon_proc_tests;
mod weight_tests;
mod wild_areas_tests;
mod world_chat_tests;
mod wyvern_tests;
mod zone_kinds_tests;
mod zones_tests;

/// The dist catalogues — see [`data::dist`]. Re-exported here because
/// nearly every user is a `game_loop::tests` module and `dist::skills()` reads
/// better in them than the full path.
pub(super) use data::dist;

/// `World::new` with the scripts put in (`scripts::install`), as the boot
/// builds it. Every fixture world starts here.
pub(crate) fn new_world(
    link: network::loginlink::CommandTx,
    max_characters_per_account: i32,
    delete_days: i32,
    starting_adena: i64,
    data: GameData,
    db: db::CmdTx,
) -> World {
    let mut world = World::new(
        link,
        max_characters_per_account,
        delete_days,
        starting_adena,
        data,
        db,
    );
    crate::scripts::install(&mut world);
    world
}

fn test_world() -> (
    World,
    db::CmdTx,
    db::CmdRx,
    UnboundedReceiver<LoginLinkCommand>,
) {
    let (link_tx, link_rx) = tokio::sync::mpsc::unbounded_channel();
    let (db_tx, db_rx) = tokio::sync::mpsc::unbounded_channel();
    let mut world =
        crate::game_loop::tests::new_world(link_tx, 7, 3, 0, GameData::for_test(), db_tx.clone());
    apply_dist_general_config(&mut world);
    // See `FloodProtectorsConfig::disabled`: fixtures drive a whole interaction
    // from a single game tick, which the shipped 1 s `Transaction` window would
    // refuse. `flood_tests` turns the protector back on to exercise it.
    world.cfg.flood_protector = data::config::FloodProtectorsConfig::disabled();
    (world, db_tx, db_rx, link_rx)
}
/// The `General.ini` values a test world must carry.
///
/// `GeneralConfig` derives `Default`, so every bool starts **false** — and for
/// a key whose shipped value is `True`, that silently exercises the disabled
/// path. Every entry below is a key where the derived default differs from what
/// this dist runs, so leaving it out changes what the fixture measures rather
/// than failing it.
///
/// It is a function because there are three `new_world` sites in these
/// fixtures and only one used to set any of this. `MultipleItemDrop` is the key
/// that proved the point: wiring it broke two tests through the one path that
/// had the block, and a third through a path that did not.
fn apply_dist_general_config(world: &mut World) {
    // `GeneralConfig` derives `Default`, so every bool starts false; these two
    // are `True` on the dist *and* default true in Java, so a test world that
    // left them off would silently exercise the disabled path (G30).
    world.cfg.general.allow_mail = true;
    world.cfg.general.multisell_amount_limit = 10000;
    // Same trap for world chat, which additionally has *numbers*: the derived
    // `Default` gives a disabled channel whose quota is 0, so turning only the
    // flag on would refuse every line for a spent quota that was never granted.
    // These are the dist's shipped values.
    world.cfg.general.world_chat_enabled = true;
    world.cfg.general.world_chat_min_level = 40;
    world.cfg.general.world_chat_points_per_day = 10;
    world.cfg.general.world_chat_interval_secs = 20;
    world.cfg.general.jail_disable_chat = true;
    world.cfg.general.allow_attachments = true;
    // Same trap again: `EnableFallingDamage` is `True` on the dist and defaults
    // true in Java, so leaving the derived `false` would make every fall-damage
    // fixture measure the disabled path.
    world.cfg.general.enable_falling_damage = true;
    // `MultipleItemDrop` is `True` on the dist **and** Java's own default, and
    // its off branch is the lossy one (one unit created, the rest discarded),
    // so a test world on the derived `false` quietly exercises item loss.
    world.cfg.general.multiple_item_drop = true;
    // `UpdateItemsOnCharStore` is `True` here though Java defaults it `false`;
    // the port stored items on every save before the key was wired, so this is
    // both the dist value and the behaviour the fixtures were written against.
    world.cfg.general.update_items_on_char_store = true;
    // The feature gates. Every one is `True`/`ON` on the dist, and every one
    // switches a whole subsystem off when false — dropping, the warehouse, the
    // refund tab, fishing, boats, cursed weapons, and where Shout/Trade go. A
    // fixture on the derived `false` does not fail; it measures a server with
    // the feature turned off, which is why these are here and not in each test.
    world.cfg.general.allow_discard_item = true;
    world.cfg.general.allow_warehouse = true;
    world.cfg.general.allow_refund = true;
    world.cfg.general.allow_fishing = true;
    world.cfg.general.allow_boat = true;
    world.cfg.general.allow_cursed_weapons = true;
    world.cfg.general.boat_broadcast_radius = 20_000;
    world.cfg.general.trade_chat = data::config::general::ChatScope::Region;
    world.cfg.general.global_chat = data::config::general::ChatScope::Region;
    // Instances: both differ from the derived default. `EjectDeadPlayerTime`
    // at 0 disables the eject entirely, and `RestorePlayerInstance` at false
    // takes the *other* logout branch — either would make a fixture measure a
    // server configured unlike this one.
    world.cfg.general.eject_dead_player_time_min = 1;
    world.cfg.general.restore_player_instance = true;
}

/// Every buff id on `oid`, in the order they are held — passive stat-pump
/// markers included. Empty when the object has no `Buffs` component.
fn all_buff_ids(world: &World, oid: i32) -> Vec<i32> {
    world
        .objects
        .get_component::<Buffs>(&oid)
        .map(|b| b.0.iter().map(|x| x.skill_id).collect())
        .unwrap_or_default()
}

/// [`all_buff_ids`] without the passives — what a player would call "my buffs".
fn live_buffs(world: &World, oid: i32) -> Vec<i32> {
    world
        .objects
        .get_component::<Buffs>(&oid)
        .map(|b| {
            b.0.iter()
                .filter(|x| !x.passive)
                .map(|x| x.skill_id)
                .collect()
        })
        .unwrap_or_default()
}
fn connect(world: &mut World, id: u32) -> UnboundedReceiver<bytes::Bytes> {
    let (out_tx, out_rx) = tokio::sync::mpsc::unbounded_channel();
    world.clients.insert(
        id,
        ClientSession::Connecting(Session::new(id, out_tx, "127.0.0.1:1".parse().unwrap())),
    );
    out_rx
}

/// A hall owned by `owner_id`, restarting at `owner_restart`.
fn hall(id: i32, owner_id: i32, owner_restart: (i32, i32, i32)) -> model::clan_hall::ClanHall {
    model::clan_hall::ClanHall {
        id,
        name: format!("Hall {id}"),
        grade: model::clan_hall::ClanHallGrade::None,
        hall_type: model::clan_hall::ClanHallType::Auctionable,
        min_bid: 0,
        lease: 0,
        deposit: 0,
        npcs: Vec::new(),
        doors: Vec::new(),
        owner_restart,
        banish: (0, 0, 0),
        owner_id,
        paid_until: 0,
    }
}

fn auth_login_body(name: &str, key: SessionKey) -> Vec<u8> {
    // readImpl order: name, playKey2, playKey1, loginKey1, loginKey2.
    let mut w = PacketWriter::new();
    w.write_string(name);
    w.write_i32(key.play_ok2);
    w.write_i32(key.play_ok1);
    w.write_i32(key.login_ok1);
    w.write_i32(key.login_ok2);
    w.into_bytes()
}
/// A minimal clan the conditions can read: id, leader and level are all they
/// look at, plus the castle id one test moves.
fn test_clan(id: i32, leader_id: i32) -> Clan {
    Clan {
        id,
        name: format!("Clan{id}"),
        leader_id,
        level: 5,
        reputation_score: 0,
        castle_id: 0,
        members: Vec::new(),
        skills: Default::default(),
        sub_pledge_skills: Default::default(),
        warehouse: Default::default(),
        char_penalty_expiry_time: 0,
        dissolving_expiry_time: 0,
        rank_privs: Default::default(),
        new_leader_id: 0,
        sub_pledges: Default::default(),
        ally_id: 0,
        ally_name: String::new(),
        ally_penalty_expiry_time: 0,
        ally_penalty_type: 0,
        blood_oath_count: 0,
        crest_id: 0,
        crest_large_id: 0,
        ally_crest_id: 0,
        variables: Default::default(),
        mastery_skill_tasks: Vec::new(),
        blood_alliance_count: 0,
    }
}

/// Whether `oid` currently holds clan skill `id` (the transient [`ClanSkills`]
/// component, not the clan's own learned list).
///
/// [`ClanSkills`]: model::components::skills::ClanSkills
fn has_clan_skill(world: &World, oid: i32, id: i32) -> bool {
    world
        .objects
        .get_component::<model::components::skills::ClanSkills>(&oid)
        .is_some_and(|c| c.0.contains_key(&id))
}

/// Component peek helpers for assertions (stage-2 shape).
/// A damage trigger with Java's constructor defaults, firing `skill_id` at
/// level 1.
fn damage_trigger(skill_id: i32) -> model::skill::effects::DamageTrigger {
    model::skill::effects::DamageTrigger {
        min_attacker_level: 1,
        max_attacker_level: i32::MAX,
        min_damage: 1,
        chance: 100,
        skill_id,
        skill_level: 1,
        target_type: model::skill::target::TargetType::Self_,
        attacker_type: model::skill::effects::AttackerType::Creature,
        skill_level_scale_to: 0,
        trigger_skills: Vec::new(),
    }
}

fn pvit(world: &World, oid: i32) -> Vitals {
    *world.objects.get_component::<Vitals>(&oid).unwrap()
}

/// `oid`'s current HP, or `0.0` once it has no `Vitals` — a corpse that has
/// been cleaned up reads as dead rather than panicking.
fn hp_of(world: &World, oid: i32) -> f64 {
    world
        .objects
        .get_component::<Vitals>(&oid)
        .map(|v| v.cur_hp)
        .unwrap_or(0.0)
}

fn pcp(world: &World, oid: i32) -> PlayerVitals {
    *world.objects.get_component::<PlayerVitals>(&oid).unwrap()
}

fn nvit(world: &World, oid: i32) -> Vitals {
    *world.objects.get_component::<Vitals>(&oid).unwrap()
}

/// Pin a swinger's auto-attack damage to a single number: no crit, no random
/// spread, and as little miss as the formula permits.
///
/// **Accuracy cannot buy a certain hit.** `Formulas.calcHitMiss` clamps its
/// chance to `980/1000`, so ~2 % of swings miss whatever the accuracy reads —
/// a test that samples one swing and compares it to another will flake about
/// once in fifty runs. Sample defensively (min or mean over several swings)
/// rather than trusting a single hit.
///
/// `crit_hit` is likewise only pinned until the next stat recompute, which
/// restores it from the class template — so a test that buffs or equips
/// between measurements has to re-apply this.
fn pin_swing_damage(world: &mut World, oid: i32) {
    let p = world
        .objects
        .get_component_mut::<CombatStats>(&oid)
        .expect("a combatant");
    p.crit_hit = 0.0;
    p.accuracy = 10_000;
    p.random_dmg = 0;
}

fn pcs(world: &World, oid: i32) -> CombatStats {
    *world.objects.get_component::<CombatStats>(&oid).unwrap()
}

fn register_cube(world: &mut World, cube: i32) {
    let mut t = data::npc_data::default_template(cube);
    t.type_name = "Folk".into();
    world.data.npc_data.insert_for_test(t);
}
fn insert_positions_for(world: &mut World, npc_id: i32) -> Vec<(i32, i32, i32)> {
    let mut out = Vec::new();
    world
        .objects
        .for_each_mut::<(&model::npc::Npc, &Position)>(|(n, p)| {
            if n.npc_id == npc_id {
                out.push((p.x, p.y, p.z));
            }
        });
    out
}

/// Object ids of every live NPC the predicate accepts, in world order.
fn npc_oids_where(world: &mut World, mut keep: impl FnMut(&model::npc::Npc) -> bool) -> Vec<i32> {
    let mut out = Vec::new();
    world.objects.for_each_mut::<&model::npc::Npc>(|n| {
        if keep(n) {
            out.push(n.object_id);
        }
    });
    out
}

/// Object ids of every live NPC with `npc_id`.
fn npcs_of(world: &mut World, npc_id: i32) -> Vec<i32> {
    npc_oids_where(world, |n| n.npc_id == npc_id)
}

/// The last-spawned NPC with `npc_id`, if any.
fn find_npc_object_id(world: &mut World, npc_id: i32) -> Option<i32> {
    npcs_of(world, npc_id).last().copied()
}

/// A `SkillLearn` row: `skill_id` at `skill_level`, learnable from character
/// level `get_level` for `level_up_sp` SP. Not auto-granted and with no item
/// requirement — the two fields a test overrides when it is testing them.
/// A bare skill-data entry, so a made-up tree entry names a skill that
/// exists (`RequestAcquireSkill` drops a learn of an unknown skill).
fn stub_skill(world: &mut World, id: i32, level: i32) {
    world.data.skill_data.insert_for_test(Skill {
        id,
        level,
        ..Default::default()
    });
}

fn skill_learn(
    skill_id: i32,
    skill_level: i32,
    name: &str,
    get_level: i32,
    level_up_sp: i64,
) -> data::skill_tree::SkillLearn {
    data::skill_tree::SkillLearn {
        skill_id,
        skill_level,
        name: name.into(),
        get_level,
        level_up_sp,
        auto_get: false,
        required_items: Vec::new(),
        ..Default::default()
    }
}

/// One `items` row as the DB hands it back, with the eight fields no fixture
/// varies already set: no enchant, no augment, no mana timer, no custom types.
/// `loc`/`loc_data` are the storage location ("INVENTORY", "PAPERDOLL", "MAIL",
/// …) and its slot.
fn item_row_at(
    object_id: i32,
    item_id: i32,
    count: i64,
    loc: &str,
    loc_data: i32,
) -> data::model::char_data::ItemRow {
    data::model::char_data::ItemRow {
        object_id,
        item_id,
        count,
        enchant_level: 0,
        loc: loc.into(),
        loc_data,
        custom_type1: 0,
        custom_type2: 0,
        mana_left: -1,
        time: 0,
        augment_mineral: 0,
        augment_option1: 0,
        augment_option2: 0,
        ensoul_options: [0; 2],
        ensoul_special_option: 0,
        appearance: Default::default(),
        attributes: Default::default(),
    }
}

/// [`item_row_at`] worn in a paperdoll slot named by its raw index, for the
/// fixtures that spell the slot as a number rather than a [`PaperdollSlot`].
fn paperdoll_row(object_id: i32, item_id: i32, slot: i32) -> data::model::char_data::ItemRow {
    item_row_at(object_id, item_id, 1, "PAPERDOLL", slot)
}

/// An `Inventory` written back out as `items` rows — what a `CharData` carries,
/// so a test can build a bag through the real add/equip logic and then load a
/// character from it. Worn items land in "PAPERDOLL" at their slot, the rest in
/// "INVENTORY".
fn inventory_rows(inv: &Inventory) -> Vec<data::model::char_data::ItemRow> {
    inv.items()
        .iter()
        .map(|it| {
            let slot = inv.paperdoll_slot_of(it.object_id);
            item_row_at(
                it.object_id,
                it.item_id,
                it.count,
                if slot.is_some() {
                    "PAPERDOLL"
                } else {
                    "INVENTORY"
                },
                slot.map(|s| s as i32).unwrap_or(0),
            )
        })
        .collect()
}

/// [`item_row_at`] worn in a paperdoll slot — what most fixtures want.
fn item_row(
    object_id: i32,
    item_id: i32,
    count: i64,
    slot: model::inventory::PaperdollSlot,
) -> data::model::char_data::ItemRow {
    item_row_at(object_id, item_id, count, "PAPERDOLL", slot as i32)
}

fn give_to_player(world: &mut World, item_id: i32, count: i64, obj_id: i32, player_id: i32) {
    let World { objects, data, .. } = world;
    objects
        .get_component_mut::<Inventory>(&player_id)
        .unwrap()
        .add_item(&data.item_data, obj_id, item_id, count);
}
/// `MultiSellChoose` body — list id, entry id, amount, then the tail the
/// server ignores.
fn multisell_choose_body(list_id: i32, entry_id: i32, amount: i64) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(list_id);
    w.write_i32(entry_id);
    w.write_i64(amount);
    w.write_i16(0);
    w.write_i32(0);
    w.write_i32(0);
    // What the window shows for an item with no attack attribute: Java's
    // `AttributeType.NONE` client id, -2. An unpaired row is never checked.
    w.write_i16(-2);
    for _ in 0..7 {
        w.write_i16(0);
    }
    // No soul crystal options, regular or special.
    w.write_u8(0);
    w.write_u8(0);
    w.into_bytes()
}

fn stat_value_of(id: i32, level: i32, stat: Stat) -> Option<f64> {
    let skills = dist::skills_owned();
    skills.get(id, level).and_then(|s| {
        s.stat_modifier_effects()
            .iter()
            .find(|m| m.stat == stat)
            .map(|m| m.amount)
    })
}

fn npc_count(world: &mut World, npc_id: i32) -> usize {
    npcs_of(world, npc_id).len()
}

fn served_html(rx: &mut UnboundedReceiver<bytes::Bytes>) -> Option<String> {
    drain(rx).iter().find_map(|p| decode_npc_html(p))
}
fn test_territory() -> Territory {
    Territory {
        form: data::spawn_data::ZoneForm::Cuboid {
            x1: -500,
            x2: 500,
            y1: -500,
            y2: 500,
        },
        min_z: -1000,
        max_z: 1000,
    }
}
/// Make player 100 the leader of clan 500 owning `castle_id` (Java
/// `isOwnerClan`: leader of the residence's owner clan).
fn own_castle(world: &mut World, castle_id: i32) {
    let clan_id = 500;
    world.clans.insert(
        clan_id,
        Clan {
            id: clan_id,
            name: "Owners".into(),
            leader_id: 100,
            level: 5,
            reputation_score: 0,
            castle_id,
            members: Vec::new(),
            skills: Default::default(),
            sub_pledge_skills: Default::default(),
            warehouse: Default::default(),
            char_penalty_expiry_time: 0,
            dissolving_expiry_time: 0,
            rank_privs: Default::default(),
            new_leader_id: 0,
            sub_pledges: Default::default(),
            ally_id: 0,
            ally_name: String::new(),
            ally_penalty_expiry_time: 0,
            ally_penalty_type: 0,
            blood_oath_count: 0,
            crest_id: 0,
            crest_large_id: 0,
            ally_crest_id: 0,
            variables: Default::default(),
            mastery_skill_tasks: Vec::new(),
            blood_alliance_count: 0,
        },
    );
    if let Some(p) = world.objects.get_component_mut::<Player>(&100) {
        p.clan_id = clan_id;
    }
}
/// The lines a refused cast condition sends of its own, in order — empty for
/// a pass or a silent refusal. A plain-text line counts as `S1_2`.
fn refusal_sms(r: &Result<(), crate::game_loop::skills::conditions::Refusal>) -> Vec<i16> {
    use crate::game_loop::skills::conditions::RefusalLine;
    fn flat(line: &RefusalLine, out: &mut Vec<i16>) {
        match line {
            RefusalLine::Sm(id) | RefusalLine::SmPc(id, _) => out.push(*id),
            RefusalLine::Text(_) => out.push(server_packets::sm_ids::S1_2),
            RefusalLine::Lines(lines) => lines.iter().for_each(|l| flat(l, out)),
        }
    }
    let mut out = Vec::new();
    if let Err(crate::game_loop::skills::conditions::Refusal(Some(line))) = r {
        flat(line, &mut out);
    }
    out
}
/// Whether any packet is a `SystemMessage` with the given id.
fn has_sm(out: &[Vec<u8>], id: i16) -> bool {
    out.iter()
        .any(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE && sm_id(p) == id)
}
fn find_ex_opcode(out_rx: &mut UnboundedReceiver<bytes::Bytes>, opcode: i16) -> Option<Vec<u8>> {
    drain(out_rx).into_iter().find(|p| is_ex(p, opcode))
}
fn give_item(world: &mut World, oid: i32, obj_id: i32, item_id: i32, count: i64) {
    let World { objects, data, .. } = world;
    objects
        .get_component_mut::<Inventory>(&oid)
        .unwrap()
        .add_item(&data.item_data, obj_id, item_id, count);
}

/// Land a buff straight onto the target, bypassing the cast pipeline.
fn land_skill_on_target(world: &mut World, skill_id: i32, target: i32) {
    let skill = skill_by_id(world, skill_id, 1).expect("registered");
    effects::apply_skill_effects(world, target, target, &skill);
}
/// A zone inserted mid-test postdates every spawned player's `ZoneFlags`
/// mask, and the sweeps gate on that mask (as Java gates on the
/// revalidate-fed `_characterList`). Production order is zones-at-boot,
/// players-revalidate-on-enter; re-run that revalidate here.
fn refresh_zone_masks(world: &mut World) {
    let ids: Vec<i32> = world.in_game_player_oids().collect();
    for id in ids {
        zones::revalidate_zone(world, id, true);
    }
}
/// Load the real item catalog + multisell lists (the empty test data has no
/// lists, and the loader validates ingredients/products against item templates).
fn load_real_multisell_data(world: &mut World, dist_loc: &str) {
    world.data.item_data = dist::items_owned();
    world.data.multisells =
        MultisellData::load_from(dist_loc, &world.data.item_data, true, true).into();
}
fn hate_on(world: &World, npc: i32, target: i32) -> f64 {
    world
        .objects
        .get_component::<AggroList>(&npc)
        .and_then(|a| a.0.get(&target))
        .map(|i| i.hate)
        .unwrap_or(0.0)
}
/// The write side of [`hate_on`]: seed one aggro row on an already-spawned NPC,
/// standing in for the `Attackable.addDamageHate` a real hit would have done.
fn add_hate(world: &mut World, npc: i32, attacker: i32, hate: f64, damage: f64) {
    world
        .objects
        .get_component_mut::<AggroList>(&npc)
        .unwrap()
        .0
        .insert(attacker, model::npc::AggroInfo { hate, damage });
}
fn pbuffs(world: &World, oid: i32) -> usize {
    all_buff_ids(world, oid).len()
}

fn dummy_char(object_id: i32, name: &str) -> CharData {
    CharData {
        object_id,
        name: name.into(),
        account_name: "bob".into(),
        level: 1,
        max_hp: 80,
        cur_hp: 80.0,
        max_mp: 30,
        cur_mp: 30.0,
        cur_cp: 0.0,
        face: 0,
        hair_style: 0,
        hair_color: 0,
        sex: 0,
        x: 1,
        y: 2,
        z: 3,
        heading: 0,
        lost_exp_on_death: 0,
        online_time: 0,
        exp: 0,
        sp: 0,
        reputation: 0,
        pk_kills: 0,
        raidboss_points: 0,
        pvp_kills: 0,
        rec_have: 0,
        rec_left: 20,
        clan_id: 0,
        clan_privs: 0,
        clan_create_expiry_time: 0,
        clan_join_expiry_time: 0,
        create_date: "2026-01-15".to_string(),
        power_grade: 0,
        pledge_type: 0,
        race: 0,
        class_id: 0,
        base_class_id: 0,
        delete_time: 0,
        last_access: 0,
        vitality_points: 0,
        pccafe_points: 0,
        fame: 0,
        bookmark_slot: 0,
        bookmarks: Vec::new(),
        prime_points: 0,
        account_vars: Vec::new(),
        title: String::new(),
        title_color: data::model::APPEARANCE_DEFAULT_TITLE_COLOR,
        friend_memos: Vec::new(),
        premium_items: Vec::new(),
        contacts: Vec::new(),
        access_level: 0,
        noble: false,
        exalted: false,
        faction: 0,
        subclasses: Vec::new(),
        lvl_joined_academy: 0,
        apprentice: 0,
        sponsor: 0,
        char_slot: 0,
        items: vec![],
        skills: vec![],
        skills_by_index: Default::default(),
        hennas_by_index: Default::default(),
        shortcuts_by_index: Default::default(),
        hennas: vec![],
        recipe_book: vec![],
        variables: vec![],
        daily_missions: vec![],
        pets: vec![],
        summons: vec![],
        summon_effects: Default::default(),
        shortcuts: vec![],
        macros: vec![],
        friends: vec![],
        quests: Default::default(),
        skill_reuses: vec![],
        skill_buffs: vec![],
        item_reuses: vec![],
        effects_by_index: Default::default(),
        dwarven_recipes_by_index: Default::default(),
    }
}

fn human_fighter_template() -> data::player_template::PlayerTemplate {
    let mut hp_table = vec![0.0; 90];
    let mut mp_table = vec![0.0; 90];
    hp_table[1] = 80.0;
    mp_table[1] = 30.0;
    data::player_template::PlayerTemplate {
        class_id: 0,
        base_str: 40,
        base_dex: 30,
        base_con: 43,
        base_int: 21,
        base_wit: 11,
        base_men: 25,
        hp_table,
        mp_table,
        creation_points: vec![(-71338, 258271, -3104)],
        // Every one of the 89 dist class templates declares 4; the blow
        // formula reads it bare-handed when the fist template is not loaded.
        base_crit_rate: 4,
        ..Default::default()
    }
}

fn character_create_body(name: &str, class_id: i32) -> Vec<u8> {
    // readImpl: name, race, isFemale, classId, 6 stat ints, hairStyle, hairColor, face.
    let mut w = PacketWriter::new();
    w.write_string(name);
    w.write_i32(0); // race
    w.write_i32(0); // isFemale
    w.write_i32(class_id);
    for _ in 0..6 {
        w.write_i32(0);
    }
    w.write_i32(0); // hairStyle
    w.write_i32(0); // hairColor
    w.write_i32(0); // face
    w.into_bytes()
}
fn knows(world: &World, skill_id: i32, who: i32) -> bool {
    world
        .objects
        .get_component::<SkillBook>(&who)
        .is_some_and(|b| b.0.contains_key(&skill_id))
}
/// Reproduction: character creation must actually insert against the real
/// characters schema and report success (the "can't create" report).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn character_create_inserts_into_real_schema() {
    // The real schema, from the migrations.
    let test_db = migration::testing::migrated_db("create").await;
    let url = test_db.url.clone();

    let (db_tx, db_cmd_rx) = tokio::sync::mpsc::unbounded_channel();
    let (db_event_tx, db_event_rx) = std::sync::mpsc::channel();
    let db_handle = db::spawn(
        url,
        1,
        7,
        db::IdManagerBoot::dist(false),
        db::GroundItemBootConfig {
            save_dropped_item: false,
            clear_dropped_item_table: false,
            empty_dropped_item_table_after_load: false,
        },
        db_cmd_rx,
        crate::game_loop::channel::db_event_tx(db_event_tx),
    );

    let (link_tx, _link_rx) = tokio::sync::mpsc::unbounded_channel();
    let data = GameData {
        root: String::new(),
        experience: data::ExperienceData::empty().into(),
        player_templates: data::PlayerTemplateData::from_vec(vec![human_fighter_template()]).into(),
        skill_trees: data::SkillTreeData::empty().into(),
        sell_buff_data: data::sell_buff_data::SellBuffData::default().into(),
        beauty_shop: Default::default(),
        seed_of_destruction: Default::default(),
        pledge_skill_trees: data::PledgeSkillTreeData::empty().into(),
        stat_bonus: data::StatBonus::empty().into(),
        action_data: data::ActionData::empty().into(),
        item_data: data::ItemData::empty().into(),
        initial_equipment: data::InitialEquipmentData::empty().into(),
        initial_shortcuts: data::InitialShortcutData::empty().into(),
        skill_data: data::SkillData::empty().into(),
        npc_data: data::NpcData::empty().into(),
        cubic_data: data::CubicData::empty().into(),
        fishing_data: data::FishingData::empty().into(),
        pet_data: Default::default(),
        npc_ai_skills: Default::default(),
        spawn_data: data::SpawnData::empty().into(),
        hit_condition_bonus: data::HitConditionBonusData::default().into(),
        karma: data::KarmaLossData::empty().into(),
        enchant_hp_bonus: data::EnchantHpBonusData::empty().into(),
        ensoul: data::EnsoulData::empty().into(),
        elemental_items: Default::default(),
        mentor_coins: Default::default(),
        combination_items: Default::default(),
        alchemy: Default::default(),
        monster_book: Default::default(),
        arena_events: Default::default(),
        appearance: Default::default(),
        item_crystallization: Default::default(),
        clan_levels: data::clan_level_data::ClanLevelData::load_from(data::DIST_GAME).into(),
        clan_masteries: Default::default(),
        clan_shop: Default::default(),
        daily_missions: Default::default(),
        agathions: data::AgathionData::empty().into(),
        experience_loss: data::ExperienceLossData::empty().into(),
        map_region: data::MapRegionData::empty().into(),
        zone_data: data::ZoneData::empty().into(),
        door_data: data::DoorData::empty().into(),
        static_object_data: data::StaticObjectData::empty().into(),
        shuttles: Default::default(),
        fences: Default::default(),
        pet_skills: Default::default(),
        buy_lists: data::BuyListData::empty().into(),
        multisells: MultisellData::empty().into(),
        instance_templates: data::instance_data::InstanceData::empty().into(),
        item_auctions: data::item_auction_data::ItemAuctionData::empty().into(),
        scheme_buffer: data::SchemeBufferData::default().into(),
        hennas: data::HennaData::empty().into(),
        manor: data::manor_data::ManorData::empty().into(),
        recipes: data::RecipeData::empty().into(),
        routes: Default::default(),
        sayune: Default::default(),
        categories: data::CategoryData::empty().into(),
        class_list: data::class_list_data::ClassListData::load_from(data::DIST_GAME).into(),
        cursed_weapons: data::CursedWeaponData::empty().into(),
        four_sepulchers: data::FourSepulchersData::empty().into(),
        siege_towers: rustc_hash::FxHashMap::default().into(),
        flame_tower_zones: rustc_hash::FxHashMap::default().into(),
        siege_settings: Default::default(),
        siege_schedule: rustc_hash::FxHashMap::default().into(),
        residence_restart_points: rustc_hash::FxHashMap::default().into(),
        fort_siege: Default::default(),
        clan_halls: rustc_hash::FxHashMap::default().into(),
        castle_siege_guards: data::castle_siege_guards::CastleSiegeGuards::empty().into(),
        residence_functions: data::residence_function_data::ResidenceFunctionData::default().into(),
        teleporters: data::TeleporterData::empty().into(),
        transforms: data::TransformData::empty().into(),
        armor_sets: data::armor_set_data::ArmorSetData::empty().into(),
        enchant: data::EnchantData::for_test().into(),
        enchant_skill_groups: data::EnchantSkillGroups::empty().into(),
        variations: data::VariationData::empty().into(),
        options: data::OptionData::empty().into(),
        admin: data::AdminData::empty().into(),
        combat_caps: data::CombatCaps::default(),
        gm: data::GmSettings::default(),
        skill_check: data::SkillCheckSettings::default(),
        default_access_level: 0,
    };
    let mut world = crate::game_loop::tests::new_world(link_tx, 7, 3, 0, data, db_tx);
    apply_dist_general_config(&mut world);
    // As in `test_world`: fixtures drive a whole interaction from one tick.
    world.cfg.flood_protector = data::config::FloodProtectorsConfig::disabled();

    let (out_tx, _out_rx) = tokio::sync::mpsc::unbounded_channel();
    let account = format!("acct{}", std::process::id());
    let s = lobby_session(1, out_tx, &account, vec![]);
    world.clients.insert(1, ClientSession::InLobby(s));

    let name = format!("Tc{}", std::process::id() % 100000);
    handle_character_create(&mut world, 1, &character_create_body(&name, 0));

    // The DB thread pushes its boot-time loads first (id block, clans, mail,
    // …). That list grows with every milestone — enumerating it here
    // rotted more than once — so instead skip everything that is not an event
    // this test asserts on. A create that never answers still fails via the
    // recv timeout.
    let next_event = || loop {
        match db_event_rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            crate::game_loop::channel::GameEvent::Db(
                e @ (DbEvent::CharacterCreated { .. } | DbEvent::CharactersLoaded { .. }),
            ) => return e,
            _ => continue,
        }
    };
    // The DB thread sends the reloaded list, then reports the insert.
    match next_event() {
        DbEvent::CharactersLoaded { chars, .. } => {
            assert_eq!(chars.len(), 1);
            assert_eq!(chars[0].name, name);
            assert_eq!(chars[0].class_id, 0);
            assert_eq!(chars[0].x, -71338);
        }
        _ => panic!("expected CharactersLoaded"),
    }
    match next_event() {
        DbEvent::CharacterCreated { result, .. } => {
            assert_eq!(
                result,
                db::CreateResult::Ok,
                "character insert failed against real schema"
            );
        }
        _ => panic!("expected CharacterCreated"),
    }

    // Clean up the copied database.
    world.db.send(db::DbCommand::Shutdown).ok();
    tokio::task::spawn_blocking(move || db_handle.join())
        .await
        .unwrap()
        .ok();
    test_db.remove().await;
}

fn magic_skill_use_body(magic_id: i32, ctrl: bool) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(magic_id);
    w.write_i32(if ctrl { 1 } else { 0 });
    w.write_u8(0); // shiftPressed
    w.into_bytes()
}

fn magic_skill_use_body_shift(magic_id: i32, ctrl: bool) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(magic_id);
    w.write_i32(if ctrl { 1 } else { 0 });
    w.write_u8(1); // shiftPressed — Java `dontMove`
    w.into_bytes()
}

/// The `SystemMessage` id of a packet (opcode 0x62 + LE i16 id).
fn sm_id(pkt: &[u8]) -> i16 {
    assert_eq!(
        pkt[0],
        server_packets::opcodes::SYSTEM_MESSAGE,
        "not a SystemMessage: 0x{:02x}",
        pkt[0]
    );
    i16::from_le_bytes([pkt[1], pkt[2]])
}

/// A world with a mage-ish class-0 template (m.atk/m.def/cast speed set,
/// level-5 HP/MP/CP tables) and three castable skills: a Wind-Strike-like
/// nuke (1177, `EnemyOnly`, `MagicalAttack` power 12, 10 s reuse), a
/// Battle-Heal-like heal (1015, `Target`, power 83), and a Might-like
/// buff-on-other (1068, `Target`, P.Atk +8%).
fn cast_test_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (link_tx, link_rx) = tokio::sync::mpsc::unbounded_channel();
    let (db_tx, db_rx) = tokio::sync::mpsc::unbounded_channel();

    let template = cast_test_template();
    let mut data = GameData::for_test();
    data.player_templates = data::PlayerTemplateData::from_vec(vec![template]).into();
    insert_cast_test_skills(&mut data, cast_test_base_skill());

    let mut world = crate::game_loop::tests::new_world(link_tx, 7, 3, 0, data, db_tx.clone());
    apply_dist_general_config(&mut world);
    // As in `test_world`: fixtures drive a whole interaction from one tick.
    world.cfg.flood_protector = data::config::FloodProtectorsConfig::disabled();
    (world, db_rx, link_rx)
}

/// [`cast_test_world`]'s class-0 template: m.atk/m.def/cast speed set and
/// level-5 HP/MP/CP tables.
fn cast_test_template() -> data::player_template::PlayerTemplate {
    let mut hp_table = vec![0.0; 90];
    let mut mp_table = vec![0.0; 90];
    let mut cp_table = vec![0.0; 90];
    hp_table[5] = 100.0;
    mp_table[5] = 50.0;
    cp_table[5] = 100.0;
    data::player_template::PlayerTemplate {
        class_id: 0,
        base_str: 40,
        base_dex: 30,
        base_con: 43,
        base_int: 21,
        base_wit: 11,
        base_men: 25,
        base_p_atk: 100,
        base_m_atk: 100,
        base_m_def: 60,
        base_p_atk_spd: 300,
        base_m_atk_spd: 333,
        // base_m_crit_rate stays 0 → magic crits can never roll, keeping
        // damage/heal numbers deterministic.
        hp_table,
        mp_table,
        cp_table,
        // The dist-universal 4 — the blow formula's bare-hand `weaponCritical`
        // when the fist template is not loaded.
        base_crit_rate: 4,
        // Java's `baseSafeFall` / `baseBreath` defaults, which the loader
        // applies to an absent attribute.
        base_safe_fall: 333,
        base_breath: 100,
        ..Default::default()
    }
}

/// The skill every [`cast_test_world`] skill is built from with `..base`:
/// an active, single-target, 600-range magic skill with a 4 s cast.
fn cast_test_base_skill() -> data::model::skill::Skill {
    data::model::skill::Skill {
        effect_names: Vec::new(),
        self_continuous: false,
        synergy: false,
        not_broadcastable: false,
        necessary_toggle: false,
        attach_toggle_group_id: -1,
        attach_skills: Vec::new(),
        fly: None,
        basic_property: model::skill::BasicProperty::None,
        conditions: Vec::new(),
        target_conditions: Vec::new(),
        passive_conditions: Vec::new(),
        without_action: false,
        is_suicide_attack: false,
        is_mentoring: false,
        is_recovery_herb: false,
        icon: String::from("icon.skill0000"),
        trait_type: model::skill::traits::TraitType::None,
        static_reuse: false,
        item_consume_id: 0,
        item_consume_count: 0,
        id: 0,
        level: 1,
        name: String::new(),
        display_id: None,
        operate_type: OperateType::Active,
        is_continuous: false,
        target_type: TargetType::Other,
        magic_type: 1,
        magic_level: 0,
        effect_point: 0,
        blocked_in_olympiad: false,
        cast_range: 600,
        effect_range: 1100,
        hit_time: 4000,
        next_action: Default::default(),
        abnormal_resists: Vec::new(),
        hit_cancel_time: 0.0,
        cool_time: 0,
        reuse_delay: 0,
        reuse_delay_group: -1,
        mp_consume: 7,
        mp_initial_consume: 2,
        hp_consume: 0,
        abnormal_time: 0,
        abnormal_level: 0,
        abnormal_type: "NONE".into(),
        activate_rate: -1,
        lvl_bonus_rate: 0,
        magic_critical_rate: 0.0,
        over_hit: false,
        soul_max_consume_count: 0,
        is_triggered_skill: false,
        charge_consume_count: 0,
        abnormal_visuals: Vec::new(),
        toggle_group_id: 0,
        affect_scope: AffectScope::Single,
        affect_object: AffectObject::All,
        affect_range: 0,
        affect_limit: (0, 0),
        fan_range: [0; 4],
        attribute_type: None,
        sub_level: 0,
        attribute_value: 0,
        end_effects: Vec::new(),
        start_effects: Vec::new(),
        channeling_effects: Vec::new(),
        mp_per_channeling: 0,
        channeling_skill_id: 0,
        channeling_tick_ms: 0,
        channeling_start_ms: 0,
        can_be_dispelled: true,
        is_debuff: false,
        excluded_from_check: false,
        shared_with_summon: true,
        stay_after_death: false,
        delete_abnormal_on_leave: false,
        can_cast_while_disabled: false,
        removed_on_damage: false,
        removed_on_any_action_except_move: false,
        abnormal_instant: false,
        irreplaceable_buff: false,
        subordination_abnormal_type: "NONE".into(),
        fame_point_consume: 0,
        clan_rep_consume: 0,
        block_action_use_skill: false,
        display_in_list: true,
        hiding_messages: false,
        operate_code: String::new(),
        self_effects: Vec::new(),
        pve_effects: Vec::new(),
        pvp_effects: Vec::new(),
        effects: vec![],
    }
}

/// Seed [`cast_test_world`]'s castable skills, each `..base`.
fn insert_cast_test_skills(data: &mut GameData, base: data::model::skill::Skill) {
    use data::model::skill::Skill;
    use data::model::skill::effects::{SkillEffect, StatModifierEffect};
    use data::model::stats::{Stat, StatModifierType};

    data.skill_data.insert_for_test(Skill {
        id: 1177,
        name: "Wind Strike".into(),
        // ENEMY, as Wind Strike from level 2: level 1's ENEMY_ONLY refuses a
        // neutral player even under Ctrl, and these tests nuke one.
        target_type: TargetType::Enemy,
        effect_point: -92,
        blocked_in_olympiad: false,
        reuse_delay: 10_000,
        effects: vec![SkillEffect::MagicalDamage {
            power: 12.0,
            debuff_modifier: 1.0,
            races: Vec::new(),
            race_modifier: 1.0,
        }],
        ..base.clone()
    });
    data.skill_data.insert_for_test(Skill {
        id: 1015,
        name: "Battle Heal".into(),
        target_type: TargetType::Target,
        effect_point: 100,
        blocked_in_olympiad: false,
        hit_time: 1000,
        effects: vec![SkillEffect::Heal { power: 83.0 }],
        ..base.clone()
    });
    data.skill_data.insert_for_test(Skill {
        id: 1068,
        name: "Might".into(),
        target_type: TargetType::Target,
        effect_point: 100,
        blocked_in_olympiad: false,
        hit_time: 1000,
        abnormal_time: 20,
        abnormal_level: 1,
        abnormal_type: "PA_UP".into(),
        effects: vec![SkillEffect::StatModifier(StatModifierEffect {
            stat: Stat::PhysicalAttack,
            mode: StatModifierType::Per,
            amount: 8.0,
            armor_condition: 0,
            weapon_condition: 0,
            qualifier: None,
            two_handed: false,
            hp_percent: 0,
        })],
        ..base.clone()
    });
    // Power Strike 3 — the canonical physical attack skill (`magic_type: 0`).
    data.skill_data.insert_for_test(Skill {
        id: 3,
        name: "Power Strike".into(),
        target_type: TargetType::EnemyOnly,
        magic_type: 0,
        magic_level: 0,
        effect_point: -52,
        blocked_in_olympiad: false,
        hit_time: 1000,
        reuse_delay: 3000,
        effects: vec![SkillEffect::PhysicalDamage {
            power: 30.0,
            p_atk_mod: 1.0,
            p_def_mod: 1.0,
            critical_chance: 10.0,
            ignore_shield_defence: false,
            abnormals: Vec::new(),
            abnormal_damage_mod: 1.0,
            abnormal_power_mod: 1.0,
            races: Vec::new(),
            race_modifier: 1.0,
        }],
        ..base.clone()
    });
    // Decrease Speed 1160 — a single-target debuff: Speed -20% (PER) on an
    // enemy. `effect_point` negative → `is_bad`. The magic-level/activate/
    // lvl-bonus trio matches dist level 1 so the landing-rate roll and its
    // caster-facing chance line compute the real 90 (constrained) vs a low-level mob.
    data.skill_data.insert_for_test(Skill {
        id: 1160,
        name: "Decrease Speed".into(),
        target_type: TargetType::EnemyOnly,
        magic_level: 35,
        activate_rate: 80,
        lvl_bonus_rate: 30,
        magic_critical_rate: 0.0,
        effect_point: -331,
        blocked_in_olympiad: false,
        hit_time: 1000,
        abnormal_time: 60,
        abnormal_type: "SPEED_DOWN".into(),
        effects: [
            Stat::RunSpeed,
            Stat::WalkSpeed,
            Stat::SwimRunSpeed,
            Stat::SwimWalkSpeed,
        ]
        .into_iter()
        .map(|stat| {
            SkillEffect::StatModifier(StatModifierEffect {
                stat,
                mode: StatModifierType::Per,
                amount: -20.0,
                armor_condition: 0,
                weapon_condition: 0,
                qualifier: None,
                two_handed: false,
                hp_percent: 0,
            })
        })
        .collect(),
        ..base.clone()
    });
    // Vampiric Touch 1147 — HpDrain: magic damage + 40% self-heal.
    data.skill_data.insert_for_test(Skill {
        id: 1147,
        name: "Vampiric Touch".into(),
        target_type: TargetType::Enemy,
        effect_point: -143,
        blocked_in_olympiad: false,
        hit_time: 1000,
        effects: vec![SkillEffect::HpDrain {
            power: 18.0,
            percentage: 40.0,
        }],
        ..base.clone()
    });
    // Backstab 30 — a dagger blow requiring a flank (backstab: true).
    data.skill_data.insert_for_test(Skill {
        id: 30,
        name: "Backstab".into(),
        target_type: TargetType::Enemy,
        magic_type: 0,
        magic_level: 0,
        effect_point: -305,
        blocked_in_olympiad: false,
        hit_time: 1000,
        effects: vec![SkillEffect::Blow {
            power: 1107.0,
            chance_boost: 400.0,
            critical_chance: Some(5.0),
            backstab: true,
            abnormals: Vec::new(),
            abnormal_power: 0.0,
        }],
        ..base.clone()
    });
    // Mortal Blow 16 — a FatalBlow (no flank requirement).
    data.skill_data.insert_for_test(Skill {
        id: 16,
        name: "Mortal Blow".into(),
        target_type: TargetType::Enemy,
        magic_type: 0,
        magic_level: 0,
        effect_point: -52,
        blocked_in_olympiad: false,
        hit_time: 1000,
        effects: vec![SkillEffect::Blow {
            power: 73.0,
            chance_boost: 200.0,
            critical_chance: Some(0.0),
            backstab: false,
            abnormals: Vec::new(),
            abnormal_power: 0.0,
        }],
        ..base.clone()
    });
    // A slow self-buff (10 s cast) used as the interruptible victim cast.
    data.skill_data.insert_for_test(Skill {
        id: 91,
        name: "Slow Aura".into(),
        target_type: TargetType::Self_,
        cast_range: 0,
        effect_range: 0,
        hit_time: 10_000,
        abnormal_time: 20,
        abnormal_type: "PD_UP".into(),
        effects: vec![SkillEffect::StatModifier(StatModifierEffect {
            stat: Stat::PhysicalDefence,
            mode: StatModifierType::Per,
            amount: 8.0,
            armor_condition: 0,
            weapon_condition: 0,
            qualifier: None,
            two_handed: false,
            hp_percent: 0,
        })],
        ..base.clone()
    });
    // Venomous Poison — a *monster* skill, seeded here because quest 421's
    // trees cast it for real. `SkillData::empty()` means an unregistered id
    // makes `npc_cast` return false and emit nothing, which is
    // indistinguishable from a working port that simply did not fire. Any
    // test asserting an NPC cast needs its skill present.
    data.skill_data.insert_for_test(Skill {
        id: 4243,
        name: "Venomous Poison".into(),
        target_type: TargetType::EnemyOnly,
        abnormal_time: 30,
        abnormal_type: "POISON".into(),
        is_debuff: true,
        effects: vec![SkillEffect::DamOverTime {
            power: 10.0,
            ticks: 5,
            can_kill: false,
        }],
        ..base
    });
}
/// A session authenticated as `account` and sitting in the lobby with `chars`
/// on the list — the first two rungs every test session climbs.
fn lobby_session(
    client_id: u32,
    out_tx: UnboundedSender<bytes::Bytes>,
    account: &str,
    chars: Vec<CharData>,
) -> Session<session::InLobby> {
    Session::new(client_id, out_tx, "127.0.0.1:1".parse().unwrap())
        .into_authenticated(account.into(), SessionKey::new(1, 2, 3, 4))
        .into_lobby(chars)
}

/// The database's answer to the select `client_id` has pending.
fn answer_select(world: &mut World, client_id: u32, chr: Option<CharData>) {
    let Some(ClientSession::InLobby(s)) = world.clients.get(&client_id) else {
        panic!("client {client_id} is not in the lobby");
    };
    let request = s.state.pending_select.expect("a select waits").request;
    crate::game_loop::client::lobby::select::on_selected_character_loaded(
        world, client_id, request, chr,
    );
}

/// `CharacterSelect` whose row in the database is still what the list shows.
fn select_unchanged(world: &mut World, client_id: u32, slot: i32) {
    let Some(ClientSession::InLobby(s)) = world.clients.get(&client_id) else {
        panic!("client {client_id} is not in the lobby");
    };
    let chr = s.char_at(slot).cloned();
    crate::game_loop::client::lobby::select::handle_character_select(
        world,
        client_id,
        &slot.to_le_bytes(),
    );
    answer_select(world, client_id, chr);
}

/// The next rung: entering the world as `bundle`. `chars` only matters to the
/// tests that read the account's character list back.
fn entering_session(
    client_id: u32,
    out_tx: UnboundedSender<bytes::Bytes>,
    chars: Vec<CharData>,
    bundle: PlayerData,
) -> Session<session::Entering> {
    lobby_session(client_id, out_tx, "bob", chars).into_entering(bundle)
}

fn get_test_session(
    client_id: u32,
    out_tx: UnboundedSender<bytes::Bytes>,
    bundle: PlayerData,
) -> Session<session::Entering> {
    entering_session(client_id, out_tx, vec![], bundle)
}

/// The last rung: `bundle` in-game as `client_id` — session, spawn and client
/// map — with its outbound queue handed back.
fn ingame_bundle(
    world: &mut World,
    client_id: u32,
    chars: Vec<CharData>,
    bundle: PlayerData,
) -> UnboundedReceiver<bytes::Bytes> {
    let (out_tx, out_rx) = tokio::sync::mpsc::unbounded_channel();
    let (session, spawn) = entering_session(client_id, out_tx, chars, bundle).into_ingame();
    crate::game_loop::client::lobby::enter_world::spawn_into(spawn, world);
    world
        .clients
        .insert(client_id, ClientSession::InGame(session));
    out_rx
}

/// An `InGame` level-5 player knowing every `cast_test_world` skill, with
/// full MP/CP.
fn ingame_caster(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    x: i32,
    y: i32,
) -> UnboundedReceiver<bytes::Bytes> {
    let mut chr = dummy_char(object_id, &format!("P{object_id}"));
    chr.level = 5;
    chr.cur_mp = 50.0;
    chr.cur_hp = 100.0;
    chr.x = x;
    chr.y = y;
    chr.z = 0;
    chr.skills = vec![(1177, 1, 0), (1015, 1, 0), (1068, 1, 0), (91, 1, 0)];
    let player = Player::from_char(&world.data, &chr);
    let out_rx = ingame_bundle(world, client_id, vec![], player);
    world
        .objects
        .get_component_mut::<PlayerVitals>(&object_id)
        .unwrap()
        .cur_cp = 100.0;
    out_rx
}

/// Everything queued on an unbounded channel right now, in send order.
fn drain_rx<T>(rx: &mut UnboundedReceiver<T>) -> Vec<T> {
    let mut out = Vec::new();
    while let Ok(v) = rx.try_recv() {
        out.push(v);
    }
    out
}

/// The outbound queue carries `Bytes` (shared broadcast payloads); tests
/// assert against owned `Vec<u8>`, so materialize here rather than at every
/// assertion.
fn drain(rx: &mut UnboundedReceiver<bytes::Bytes>) -> Vec<Vec<u8>> {
    drain_rx(rx).iter().map(|p| p.to_vec()).collect()
}

/// How many packets waiting on `rx` carry `opcode`. Drains the queue.
fn drain_count(rx: &mut UnboundedReceiver<bytes::Bytes>, opcode: u8) -> usize {
    drain(rx)
        .iter()
        .filter(|p| p.first() == Some(&opcode))
        .count()
}

fn requests(rx: &std::sync::mpsc::Receiver<PathRequest>) -> Vec<PathRequest> {
    let mut out = Vec::new();
    while let Ok(r) = rx.try_recv() {
        out.push(r);
    }
    out
}

/// The base every test buff starts from: landed, displayed, non-passive, never
/// expiring, with no abnormal state, visuals or blocks. Tests name only what
/// they care about and inherit the rest —
/// `ActiveBuff { skill_id: FOO, ..test_buff() }`.
///
/// [`model::skill::active_buff::ActiveBuff::passive_pump`] is the production sibling for the
/// synthetic stat pumps; this one is the *timed buff* shape that tests hand-roll.
fn test_buff() -> model::skill::active_buff::ActiveBuff {
    model::skill::active_buff::ActiveBuff {
        displayed: true,
        skill_id: 0,
        skill_level: 1,
        abnormal_type_client_id: 0,
        abnormal_type: "NONE".to_string(),
        abnormal_level: 0,
        slot: model::skill::BuffSlot::Buff,
        expires_at_tick: u64::MAX,
        abnormal_time: 0,
        passive: false,
        effect_flags: 0,
        item_potion: false,
        abnormal_visuals: Vec::new(),
        blocked_abnormals: Vec::new(),
        effector_oid: 0,
        in_use: true,
        hide_start_message: false,
        sub_level: 0,
        aura: false,
        effects: Vec::new(),
    }
}

/// Stamp a [`test_buff`] carrying `flags` straight onto an existing `Buffs`
/// component — the state a flag gate reads, without going through a real cast.
/// Pass `0` for a buff that is only there to be counted or snapshotted.
///
/// The creature must already carry `Buffs`; a target that does not (a pet, a
/// freshly spawned mob) needs `add_components` with a built list instead.
fn give_flag_buff(world: &mut World, oid: i32, skill_id: i32, flags: u64) {
    world
        .objects
        .get_component_mut::<Buffs>(&oid)
        .expect("target has a Buffs component")
        .0
        .push(model::skill::active_buff::ActiveBuff {
            skill_id,
            effect_flags: flags,
            ..test_buff()
        });
}

/// The `(trait, value)` pairs a skill's `DefenceTrait` effect carries — the
/// per-trait resistances — or `None` when the skill has no such effect.
fn defence_traits(skill: &Skill) -> Option<&[(model::skill::traits::TraitType, f64)]> {
    skill.effects.iter().find_map(|e| match e {
        model::skill::effects::SkillEffect::DefenceTrait { traits } => Some(traits.as_slice()),
        _ => None,
    })
}

/// The attacker-side twin of [`defence_traits`]: what an `AttackTrait` effect
/// declares the wielder is strong against.
fn attack_traits(skill: &Skill) -> Option<&[(model::skill::traits::TraitType, f64)]> {
    skill.effects.iter().find_map(|e| match e {
        model::skill::effects::SkillEffect::AttackTrait { traits } => Some(traits.as_slice()),
        _ => None,
    })
}

/// Arm `reuse` on an existing `Reuses` component under `key` — Java's reuse
/// hash, which spans skill *and* sub-level, so it is not always the skill id.
///
/// The creature must already carry `Reuses`; build the map and `add_components`
/// it for one that does not.
fn arm_reuse(world: &mut World, oid: i32, key: i32, reuse: model::SkillReuse) {
    world
        .objects
        .get_component_mut::<Reuses>(&oid)
        .expect("target has a Reuses component")
        .0
        .insert(key, reuse);
}

fn test_stat_modifier_effect() -> model::skill::effects::StatModifierEffect {
    model::skill::effects::StatModifierEffect {
        stat: Stat::PhysicalAttack,
        mode: model::stats::StatModifierType::Per,
        amount: 1.2,
        armor_condition: 0,
        weapon_condition: 0,
        qualifier: None,
        two_handed: false,
        hp_percent: 0,
    }
}
fn ai_intention_test(world: &mut World, oid: i32, intention: NpcIntention) {
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&oid) {
        ai.intention = intention;
        ai.global_aggro = 0;
        ai.attack_timeout_tick = u64::MAX;
    }
}
/// Advance the world one tick at a time, firing due tasks each tick like
/// the real loop — a task scheduled by another task (launch → finish)
/// would never fire under a single big jump + one drain.
fn advance_ticks(world: &mut World, n: u64) {
    for _ in 0..n {
        world.tick += 1;
        apply_due_tasks(world);
    }
}

fn use_item_body(object_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(object_id);
    w.write_i32(0); // ctrl
    w.into_bytes()
}

/// A whole `UseItem` packet — [`use_item_body`] behind its opcode, for the
/// tests that go in through `on_packet` rather than calling the handler.
fn use_item_packet(object_id: i32) -> Vec<u8> {
    [vec![cop::USE_ITEM], use_item_body(object_id)].concat()
}

/// Puts a bare `Player` (built from `dummy_char`) straight into `InGame`,
/// the same session-transition chain the other tests use, and returns its
/// outbound packet receiver.
fn ingame_player(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    x: i32,
    y: i32,
    z: i32,
) -> UnboundedReceiver<bytes::Bytes> {
    let mut chr = dummy_char(object_id, &format!("P{object_id}"));
    chr.x = x;
    chr.y = y;
    chr.z = z;
    let bundle = Player::from_char(&world.data, &chr);
    ingame_bundle(world, client_id, vec![], bundle)
}

fn action_body(object_id: i32, action_id: u8) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(object_id);
    w.write_i32(0); // origin_x — unused
    w.write_i32(0); // origin_y — unused
    w.write_i32(0); // origin_z — unused
    w.write_u8(action_id);
    w.into_bytes()
}

fn target_canceld_body(target_lost: bool) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i16(if target_lost { 1 } else { 0 });
    w.into_bytes()
}

fn move_body(target: (i32, i32, i32), origin: (i32, i32, i32), movement_mode: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(target.0);
    w.write_i32(target.1);
    w.write_i32(target.2);
    w.write_i32(origin.0);
    w.write_i32(origin.1);
    w.write_i32(origin.2);
    w.write_i32(movement_mode);
    w.into_bytes()
}

/// Register a synthetic NPC template and place one instance in the world +
/// region index (the test-side mirror of `model::npc::spawn_one`).
/// Register a synthetic NPC template — the datapack has no row for these test
/// ids, so a fixture that spawns one has to invent it. `type_name` selects the
/// behaviour branch ("Monster", "Folk", "GrandBoss", …); everything else is
/// [`data::npc_data::default_template`]'s, level 85 included.
fn register_npc_kind(world: &mut World, npc_id: i32, type_name: &str) {
    let mut t = data::npc_data::default_template(npc_id);
    t.type_name = type_name.into();
    world.data.npc_data.insert_for_test(t);
}

/// [`register_npc_kind`] at an explicit level.
fn register_npc(world: &mut World, npc_id: i32, type_name: &str, level: i32) {
    let mut t = data::npc_data::default_template(npc_id);
    t.type_name = type_name.into();
    t.level = level;
    world.data.npc_data.insert_for_test(t);
}

/// [`register_npc`] with an HP pool — bosses, and the mobs a test must not
/// kill by accident. `default_template` leaves HP at 0.
fn register_npc_hp(world: &mut World, npc_id: i32, type_name: &str, level: i32, hp: f64) {
    register_npc_vitals(world, npc_id, type_name, level, hp, 0.0);
}

/// [`register_npc_hp`] with an MP pool too, for the casters.
fn register_npc_vitals(
    world: &mut World,
    npc_id: i32,
    type_name: &str,
    level: i32,
    hp: f64,
    mp: f64,
) {
    let mut t = data::npc_data::default_template(npc_id);
    t.type_name = type_name.into();
    t.level = level;
    t.base_hp_max = hp;
    t.base_mp_max = mp;
    world.data.npc_data.insert_for_test(t);
}

/// The quest-drop beat: spawn `npc_id` at `(x, y, 0)` with `level`, arm `roll`
/// as the next forced random — the drop/chance roll the kill then consumes —
/// and kill it for the fixture player, 3001. `mob_oid` must be fresh: a corpse
/// stays in the world, so a reused id would land the second kill on the first
/// carcass.
fn kill_mob_at(
    world: &mut World,
    mob_oid: i32,
    npc_id: i32,
    level: i32,
    x: i32,
    y: i32,
    roll: i32,
) {
    add_test_npc(world, mob_oid, npc_id, "Monster", level, x, y, 0);
    world.force_roll(roll);
    game_loop::npc::death::npc_do_die(world, mob_oid, 3001);
}

/// [`kill_mob_at`] at the spot these fixtures put a mob by default, `(30, 0, 0)`
/// — far enough from the player at the origin not to aggro, close enough to
/// stay in the same region.
fn kill_mob(world: &mut World, mob_oid: i32, npc_id: i32, level: i32, roll: i32) {
    kill_mob_at(world, mob_oid, npc_id, level, 30, 0, roll);
}

/// Stand `player` beside a warehouse keeper (object `oid`, a made-up npc id
/// of type `Warehouse`) and make it their last folk NPC, as talking to one
/// does: Java's warehouse packets refuse anyone not at a keeper.
fn stand_at_warehouse_keeper(world: &mut World, player: i32, oid: i32) {
    let p = *world
        .objects
        .get_component::<model::components::space::Position>(&player)
        .unwrap();
    add_test_npc(world, oid, 99_301, "Warehouse", 1, p.x + 30, p.y, p.z);
    world
        .objects
        .add_components(&player, model::components::player::LastFolkNpc(oid));
}

fn add_test_npc(
    world: &mut World,
    object_id: i32,
    npc_id: i32,
    type_name: &str,
    level: i32,
    x: i32,
    y: i32,
    z: i32,
) {
    if world.data.npc_data.get(npc_id).is_none() {
        register_npc_vitals(world, npc_id, type_name, level, 100.0, 50.0);
    }
    let (npc, extra) = model::npc::Npc::for_test(object_id, npc_id, x, y, z, 100, 50);
    world.npc_regions.insert(extra.1.0, object_id);
    world.objects.spawn(object_id, (npc, extra));
    world.npcs_by_id.entry(npc_id).or_default().push(object_id);
    // Memoized combat stats, from the template registered above (the
    // test-side mirror of `spawn_one`'s `npc_combat_stats` bundle entry).
    let cs = data::model::npc_stats::npc_combat_stats(
        world.data.npc_data.get(npc_id).expect("registered above"),
        &world.data.stat_bonus,
    );
    world.objects.add_components(&object_id, cs);
    // Reserve this id against the runtime allocator. `NPC_OID` and
    // `world.next_npc_object_id` both start at `FIRST_NPC_OBJECT_ID`, so
    // without this the *first* runtime spawn (`spawn_npc_at` — e.g. a quest
    // ambush) lands on the same object id as a fixture NPC and silently
    // replaces it: the talk you then send to "the village master" is answered
    // by a lizardman. Cost one debugging session in quest 409.
    world.next_npc_object_id = world.next_npc_object_id.max(object_id + 1);
}

const NPC_OID: i32 = game_loop::npc::FIRST_NPC_OBJECT_ID;

/// A client only sends a bypass or link a page offered it
/// (`validateHtmlAction`); a test skips the page, so this records `action` as
/// offered, bound to the last folk NPC when the player stands within
/// interaction distance of it (the NPC whose page it would have been), else
/// to no NPC.
fn offer_html_action(world: &World, client_id: u32, action: &str) {
    let origin = world
        .player_oid(client_id)
        .and_then(|player| {
            world
                .objects
                .get_component::<model::components::player::LastFolkNpc>(&player)
                .map(|last| last.0)
                .filter(|&npc| {
                    crate::game_loop::space::distance::within_3d(
                        world,
                        player,
                        npc,
                        game_loop::combat::target::INTERACTION_DISTANCE,
                    )
                })
        })
        .unwrap_or(0);
    if let Some(cache) = world
        .clients
        .get(&client_id)
        .and_then(|cs| cs.html_actions())
    {
        cache.borrow_mut().build(
            network::html_actions::HtmlActionScope::NpcHtml,
            origin,
            &format!("<a action=\"bypass -h {action}\">"),
        );
    }
}

/// `RequestBypassToServer` as the client sends it. A client only holds an
/// `npc_<objectId>_…` button after clicking that NPC, which records it as the
/// last folk NPC (`NpcClick`); the tests skip the click, so this records it
/// for them before routing — `processScriptEvent` resolves its NPC from it —
/// and offers the command ([`offer_html_action`]).
fn handle_request_bypass_to_server(world: &mut World, client_id: u32, body: &[u8]) {
    if let Some(npc) = network::client_packets::social::read_bypass_command(body)
        .as_deref()
        .and_then(|command| command.strip_prefix("npc_"))
        .and_then(|rest| rest.split_once('_'))
        .and_then(|(id, _)| id.parse::<i32>().ok())
        && let Some(player) = world.player_oid(client_id)
    {
        world
            .objects
            .add_components(&player, model::components::player::LastFolkNpc(npc));
    }
    if let Some(command) = network::client_packets::social::read_bypass_command(body) {
        offer_html_action(world, client_id, &command);
    }
    super::client::bypass::handle_request_bypass_to_server(world, client_id, body);
}

fn bypass_body(command: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_string(command);
    w.into_bytes()
}

/// Region 20_18 covers world x,y ∈ [0, 32768): flat ground at z = 0 with
/// a north-south wall at local cell x == 10 (world x 160..176) — 200
/// units tall, not enterable, and the approach cells block their east
/// exit (how real geodata encodes walls).
fn install_wall_region(world: &mut World) {
    use geo::synthetic_region;
    // `world.geo` is shared with the path worker via `Arc` — in tests nothing
    // has cloned it yet, so it can be mutated in place.
    Arc::get_mut(&mut world.geo)
        .expect("geo Arc not shared yet")
        .set_region(20, 18, synthetic_region(geo::wall_column));
}

fn validate_position_body(x: i32, y: i32, z: i32, heading: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.write_i32(heading);
    w.write_i32(0); // vehicle id
    w.into_bytes()
}

/// The next queued DB command, which must be a `StorePlayer`; returns its
/// full save payload.
fn expect_store_player(db_rx: &mut db::CmdRx) -> db::PlayerSaveData {
    match db_rx.try_recv() {
        Ok(db::DbCommand::StorePlayer { save }) => *save,
        _ => panic!("expected a StorePlayer DB command"),
    }
}

/// `RequestActionUse` body — actionId + ctrl + shift.
fn action_use_body(action_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(action_id);
    w.write_i32(0); // ctrl (an int, not a byte)
    w.write_u8(0); // shift
    w.into_bytes()
}

fn inv_count(world: &World, item_id: i32) -> i64 {
    world
        .objects
        .get_component::<Inventory>(&100)
        .map_or(0, |i| i.count_of(item_id))
}

fn learn_skill(world: &mut World, oid: i32, skill: &Skill) {
    world.data.skill_data.insert_for_test(skill.clone());
    world
        .objects
        .get_component_mut::<SkillBook>(&oid)
        .unwrap()
        .0
        .insert(skill.id, 1);
}

/// The object id carried by a `CharInfo` (opcode + GC byte + x/y/z/vehicle).
fn char_info_object_id(pkt: &[u8]) -> i32 {
    assert_eq!(pkt[0], server_packets::opcodes::CHAR_INFO);
    i32::from_le_bytes(pkt[18..22].try_into().unwrap())
}

/// The object id carried by a `DeleteObject`.
fn delete_object_id(pkt: &[u8]) -> i32 {
    assert_eq!(pkt[0], server_packets::opcodes::DELETE_OBJECT);
    i32::from_le_bytes(pkt[1..5].try_into().unwrap())
}

/// A client in the `Entering` state (post-CharSelected), ready for
/// `handle_enter_world` — unlike `ingame_player`, which skips the enter-world
/// packet path entirely.
fn entering_player(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    x: i32,
    y: i32,
    z: i32,
) -> UnboundedReceiver<bytes::Bytes> {
    let mut chr = dummy_char(object_id, &format!("P{object_id}"));
    chr.x = x;
    chr.y = y;
    chr.z = z;
    let player = Player::from_char(&world.data, &chr);
    let (out_tx, out_rx) = tokio::sync::mpsc::unbounded_channel();
    let s = get_test_session(client_id, out_tx, player);
    world
        .clients
        .insert(client_id, ClientSession::Entering(Box::new(s)));
    out_rx
}

/// The Adena (57) template — stackable Etc, type1/type2 as the dist item data
/// has them — so inventory code can stack it.
fn insert_adena_template(world: &mut World) {
    world
        .data
        .item_data
        .insert_for_test(data::item_data::template::ItemTemplate {
            item_id: 57,
            name: "Adena".into(),
            kind: data::item_data::kinds::ItemKind::Etc,
            body_part: 0,
            is_stackable: true,
            type1: 4,
            type2: 5,
            is_quest_item: false,
            ..data::item_data::template::ItemTemplate::for_test()
        });
}

/// A world tuned for melee combat: the fighter-ish class-0 template from
/// `cast_test_world` plus a synthetic exp table (level N needs (N−1)·1000)
/// and a Monster template 40001 (level 5, pDef 40, exp 2000/sp 100, a 70%
/// 5-adena drop line, 2 s corpse time).
fn combat_test_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db_rx, link_rx) = cast_test_world();
    // Levels 1-8 keep the cheap thresholds the exp/level tests are written
    // against ((N−1)·1000, then two big steps); 9-81 continue past them so the
    // fixture has the same *shape* as the dist — a table whose top row is one
    // above the highest attainable level, which is what `set_level`'s clamp
    // (Java `PlayerStat.setLevel`) reads. Without the tail, any test that puts
    // a character at level 40 would be clamped to 7.
    world.data.experience = data::ExperienceData::from_table(
        {
            let mut table = vec![0, 0, 1000, 2000, 3000, 4000, 5000, 50000, 100_000];
            for level in 9..=81i64 {
                table.push(100_000 + (level - 8) * 100_000);
            }
            table
        },
        81,
    )
    .into();
    // The caster template lacks the melee-side fields — give it reach, run
    // speed, defence, and level tables past 5 so level-ups stay sane.
    {
        let mut t = world.data.player_templates.get(0).unwrap().clone();
        t.base_atk_range = 20;
        t.base_run_spd = 115;
        t.base_p_def = 80;
        t.collision_radius = 9.0;
        for lvl in 1..=8usize {
            t.hp_table[lvl] = 100.0;
            t.mp_table[lvl] = 50.0;
            t.cp_table[lvl] = 100.0;
        }
        world.data.player_templates = data::PlayerTemplateData::from_vec(vec![t]).into();
    }
    // Adena template so auto-loot stacks it.
    insert_adena_template(&mut world);
    let mut t = data::npc_data::default_template(40001);
    t.type_name = "Monster".into();
    t.name = "Test Gremlin".into();
    t.level = 5;
    t.base_hp_max = 100.0;
    t.base_mp_max = 30.0;
    t.base_p_atk = 50.0;
    t.base_p_def = 40.0;
    t.base_m_def = 40.0;
    t.base_atk_range = 60;
    t.base_rnd_dam = 10;
    t.collision_radius = 10.0;
    t.exp = 2000.0;
    t.sp = 100.0;
    t.corpse_time = Some(2);
    t.drop_list_death.push(data::npc_data::DropHolder {
        item_id: 57,
        min: 5,
        max: 5,
        chance: 70.0,
        lucky: false,
    });
    world.data.npc_data.insert_for_test(t);
    // Loot needs a runtime id block (normally pushed by the DB thread at boot).
    world.id_pool = 0x2000_0000..0x2000_1000;
    // AutoLoot=True is the dist configuration this slice targets.
    world.cfg.character.auto_loot = true;
    // A restart lands scattered (`MaxOffsetOnTeleport`); pinned off so the
    // tests can read the spot.
    world.cfg.character.offset_on_teleport_enabled = false;
    world.cfg.character.max_offset_on_teleport = 0;
    (world, db_rx, link_rx)
}

/// Run the real per-tick systems (movement + player combat + the 1 s AI /
/// stance sweeps) alongside the scheduler, like `game_loop::run` does —
/// `advance_ticks` only fires timers.
fn advance_world(world: &mut World, n: u64) {
    for _ in 0..n {
        world.tick += 1;
        apply_due_tasks(world);
        visibility::movement_tick(world);
        combat::player_combat_tick(world);
        if world.tick.is_multiple_of(ai::NPC_THINK_PERIOD) {
            ai::npc_ai_tick(world);
            combat::stance_tick(world);
        }
    }
}

fn attack_request_body(object_id: i32) -> Vec<u8> {
    attack_request_body_shift(object_id, false)
}

fn attack_request_body_shift(object_id: i32, shift: bool) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(object_id);
    w.write_i32(0); // origin x
    w.write_i32(0); // origin y
    w.write_i32(0); // origin z
    w.write_u8(if shift { 1 } else { 0 }); // 0 simple / 1 shift click
    w.into_bytes()
}

/// Spawn the standard 5000-HP test monster at `x` and target it with the
/// caster's `Action` click.
fn spawn_targeted_monster(
    world: &mut World,
    a_rx: &mut UnboundedReceiver<bytes::Bytes>,
    npc_oid: i32,
    x: i32,
) {
    let (npc, extra) = model::npc::Npc::for_test(npc_oid, 40001, x, 0, 0, 5000, 30);
    world.npc_regions.insert(extra.1.0, npc_oid);
    world.objects.spawn(npc_oid, (npc, extra));
    let cs = data::model::npc_stats::npc_combat_stats(
        world.data.npc_data.get(40001).unwrap(),
        &world.data.stat_bonus,
    );
    world.objects.add_components(&npc_oid, cs);
    handle_action(world, 1, &action_body(npc_oid, 0));
    drain(a_rx);
}

fn shortcut_reg_body(kind: i32, combined_slot: i32, id: i32, level: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(kind);
    w.write_i32(combined_slot);
    w.write_i32(id);
    w.write_i16(level as i16);
    w.write_i16(0); // sub-level
    w.write_i32(1); // character type: player
    w.into_bytes()
}

fn make_macro_body(id: i32, name: &str, descr: &str, commands: &[(u8, i32, u8, &str)]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(id);
    w.write_string(name);
    w.write_string(descr);
    w.write_string("ac");
    w.write_i32(0); // icon
    w.write_u8(commands.len() as u8);
    for (i, (kind, d1, d2, cmd)) in commands.iter().enumerate() {
        w.write_u8((i + 1) as u8);
        w.write_u8(*kind);
        w.write_i32(*d1);
        w.write_u8(*d2);
        w.write_string(cmd);
    }
    w.into_bytes()
}

fn player_shortcuts(world: &World, oid: i32) -> Vec<Shortcut> {
    world
        .objects
        .get_component::<Shortcuts>(&oid)
        .unwrap()
        .iter()
        .copied()
        .collect()
}

fn drain_db(rx: &mut db::CmdRx) -> Vec<db::DbCommand> {
    drain_rx(rx)
}

fn say2_body(text: &str, chat_type: i32, target: Option<&str>) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_string(text);
    w.write_i32(chat_type);
    if let Some(t) = target {
        w.write_string(t);
    }
    w.into_bytes()
}

/// Parsed `CreatureSay` (test-side): (sender oid, chat type, name, text,
/// whisper tail).
fn parse_creature_say(pkt: &[u8]) -> (i32, i32, String, String, Option<(u8, u8)>) {
    assert_eq!(
        pkt[0],
        server_packets::opcodes::SAY2,
        "not a CreatureSay: 0x{:02x}",
        pkt[0]
    );
    let mut r = commons::network::PacketReader::new(&pkt[1..]);
    let oid = r.read_i32().unwrap();
    let ty = r.read_i32().unwrap();
    let name = r.read_string().unwrap();
    assert_eq!(r.read_i32().unwrap(), -1, "NpcString id slot");
    let text = r.read_string().unwrap();
    let tail = r.read_u8().map(|mask| (mask, r.read_u8().unwrap_or(0)));
    (oid, ty, name, text, tail)
}

fn join_party_body(name: &str, loot_rule_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_string(name);
    w.write_i32(loot_rule_id);
    w.into_bytes()
}

fn int_body(v: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(v);
    w.into_bytes()
}

fn name_body(name: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_string(name);
    w.into_bytes()
}

fn ex_packet(sub: u16, body: &[u8]) -> Vec<u8> {
    let mut out = vec![cop::EX_PACKET, (sub & 0xff) as u8, (sub >> 8) as u8];
    out.extend_from_slice(body);
    out
}
/// True if `packets` contains one whose first byte is `opcode`.
fn has_opcode(pkts: &[Vec<u8>], opcode: u8) -> bool {
    pkts.iter().any(|p| p[0] == opcode)
}

/// True if `pkt` is an `opcode` packet *about* `object_id` — the shape of the
/// broadcasts that lead with the subject's object id (Attack, Die, StopMove,
/// SocialAction, TargetUnselected, DeleteObject, StatusUpdate, …). A packet too
/// short to carry the id is simply not a match, rather than a panic.
fn is_for(pkt: &[u8], opcode: u8, object_id: i32) -> bool {
    pkt.len() >= 5
        && pkt[0] == opcode
        && i32::from_le_bytes(pkt[1..5].try_into().unwrap()) == object_id
}

/// The i16 that follows the opcode byte on every packet in `pkts` whose opcode
/// is `opcode` — a SystemMessage id, an `EX` sub-opcode, whichever the caller
/// asked for.
fn ids_after_opcode(pkts: &[Vec<u8>], opcode: u8) -> Vec<i16> {
    pkts.iter()
        .filter(|p| p[0] == opcode)
        .map(|p| i16::from_le_bytes([p[1], p[2]]))
        .collect()
}

/// The `RadarControl` markers in `pkts`, as `(show, kind, x, y, z)` — the five
/// ints Java's `Radar.addMarker` writes. It sends a clear leg and a show leg
/// per marker, so a single `addRadar` yields two entries.
fn radar_markers(pkts: &[Vec<u8>]) -> Vec<(i32, i32, i32, i32, i32)> {
    pkts.iter()
        .filter(|p| p[0] == server_packets::opcodes::RADAR_CONTROL)
        .map(|p| {
            let mut r = commons::network::PacketReader::new(&p[1..]);
            (
                r.read_i32().unwrap(),
                r.read_i32().unwrap(),
                r.read_i32().unwrap(),
                r.read_i32().unwrap(),
                r.read_i32().unwrap(),
            )
        })
        .collect()
}

/// The object id every `opcode` packet in `pkts` leads with — the i32 sibling
/// of [`ids_after_opcode`], over the broadcasts [`is_for`] describes. Packets
/// too short to carry an id are skipped rather than panicking.
fn subject_ids(pkts: &[Vec<u8>], opcode: u8) -> Vec<i32> {
    pkts.iter()
        .filter(|p| p.len() >= 5 && p[0] == opcode)
        .map(|p| i32::from_le_bytes(p[1..5].try_into().unwrap()))
        .collect()
}

/// The string of a `SystemMessage` whose first parameter is `Text` (the shape
/// `Player.sendMessage(String)` / `send_message` produces). `None` for other
/// packets or non-text messages. Layout: opcode, id(i16), count(u8),
/// type(u8=0 Text), then the UTF-16 string.
fn sysmsg_text(p: &[u8]) -> Option<String> {
    if p.first() != Some(&server_packets::opcodes::SYSTEM_MESSAGE)
        || p.len() < 5
        || p[3] == 0
        || p[4] != 0
    {
        return None;
    }
    commons::network::PacketReader::new(&p[5..]).read_string()
}

/// The id of a `SystemMessage` packet, whatever its parameters. Used where the
/// assertion is about *which* message was sent rather than its text — the
/// generated messages carry typed parameters, so there is no string to match.
fn sysmsg_id(p: &[u8]) -> Option<i16> {
    (p.first() == Some(&server_packets::opcodes::SYSTEM_MESSAGE) && p.len() >= 3)
        .then(|| i16::from_le_bytes([p[1], p[2]]))
}

/// The first `Int` parameter of a `SystemMessage`, walking the parameter list
/// by its type bytes. Lets a test assert on a computed number — a landing
/// chance, say — now that such messages carry typed parameters rather than a
/// pre-formatted sentence.
fn sysmsg_int(p: &[u8]) -> Option<i32> {
    if p.first() != Some(&server_packets::opcodes::SYSTEM_MESSAGE) || p.len() < 4 {
        return None;
    }
    let mut r = commons::network::PacketReader::new(&p[4..]);
    for _ in 0..p[3] {
        match r.read_u8()? {
            1 => return r.read_i32(),
            0 | 12 => {
                r.read_string()?;
            }
            2 | 3 | 5 | 13 => {
                r.read_i32()?;
            }
            4 => {
                r.read_i32()?;
                r.read_i16()?;
                r.read_i16()?;
            }
            6 => {
                r.read_i64()?;
            }
            7 | 16 => {
                for _ in 0..3 {
                    r.read_i32()?;
                }
            }
            _ => return None,
        }
    }
    None
}
/// One map region covering the origin tile, so the TOWN respawn fallback has
/// somewhere to land. `loc_id` is the id `/loc` and the restart flow report
/// back; `respawn` is where a to-village death lands.
fn with_town_at(world: &mut World, loc_id: i32, respawn: (i32, i32, i32)) {
    world.data.map_region = data::MapRegionData::from_regions(vec![data::map_region::MapRegion {
        name: "test_town".into(),
        loc_id,
        bbs: 0,
        respawn_points: vec![respawn],
        tiles: vec![(20, 18)], // the tile containing (0,0)
    }])
    .into();
}

/// [`with_town_at`] with the fixture town most tests want.
fn with_town(world: &mut World) {
    with_town_at(world, 924, (5000, 6000, -30));
}
/// Directly install a formed party (the invite flow has its own tests).
fn make_party(world: &mut World, members: &[i32], rule: LootRule) -> u32 {
    let id = world.next_party_id;
    world.next_party_id += 1;
    let seq = world.next_request_seq();
    let mut p = model::party::Party::new(members[0], rule, seq);
    for &m in &members[1..] {
        p.members.push(m);
    }
    world.parties.insert(id, p);
    for &m in members {
        world.objects.add_components(&m, PartyRef(id));
    }
    id
}

/// Put `oid` and `opponent` into the arena of stadium 0 before the battle: the
/// fixture the `isInOlympiadMode` gates are tested against.
fn start_olympiad_match(world: &mut World, oid: i32, opponent: i32) {
    use model::olympiad::{CompetitionType, Fighter, MatchState, OlympiadMatch};
    let [one, two] = [oid, opponent].map(|id| {
        Fighter::new(
            id,
            crate::game_loop::helpers::player_name_or_empty(world, id),
            0,
        )
    });
    let mut m = OlympiadMatch::new(0, CompetitionType::NonClassed, one, two);
    m.state = MatchState::BattleCountdownFirst;
    world.olympiad.matches.push(m);
    world.olympiad.in_mode.extend([oid, opponent]);
}

fn acquire_skill_body(skill_id: i32, skill_level: i32, acquire_type: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(skill_id);
    w.write_i32(skill_level);
    w.write_i32(acquire_type);
    w.into_bytes()
}

fn friend_answer_body(response: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(0);
    w.write_i32(response);
    w.into_bytes()
}

fn seed_friendship(world: &mut World, a: i32, b: i32) {
    let info = |world: &World, oid: i32| {
        let p = world.objects.get_component::<Player>(&oid).unwrap();
        FriendInfo {
            char_id: oid,
            name: p.name.clone(),
            level: p.level,
            class_id: p.class_id,
        }
    };
    let (ia, ib) = (info(world, a), info(world, b));
    world
        .objects
        .get_component_mut::<Friends>(&a)
        .unwrap()
        .0
        .push(ib);
    world
        .objects
        .get_component_mut::<Friends>(&b)
        .unwrap()
        .0
        .push(ia);
}

/// `combat_test_world` + the real dist html root, for the quest tests.
fn quest_test_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db_rx, link_rx) = combat_test_world();
    world.data.root = data::DIST_GAME.to_string();
    // Class-transfer scripts route through the G17 mechanic, which refuses a
    // class id with no template, and `combat_test_world` registers only class
    // 0. Register the whole Interlude class range rather than an enumerated
    // list — chasing individual ids cost a failing test in four separate
    // slices before this.
    {
        let base = world
            .data
            .player_templates
            .get(0)
            .cloned()
            .unwrap_or_default();
        // 0..=57 covers 1st/2nd class; 88..=135 are the Interlude 3rd classes
        // (the Saga quests transfer into these, e.g. Phoenix Knight 90).
        let all: Vec<_> = (0..=135)
            .map(|class_id| {
                let mut t = base.clone();
                t.class_id = class_id;
                t
            })
            .collect();
        world.data.player_templates = data::PlayerTemplateData::from_vec(all).into();
    }
    for (item_id, name, is_quest_item, is_stackable) in [
        (702, "Wolf Pelt", true, true),
        (809, "Bone Fragment", true, true),
        (41, "Cloth Cap", false, false),
        (42, "Leather Cap", false, false),
        (462, "Stockings", false, false),
    ] {
        world
            .data
            .item_data
            .insert_for_test(data::item_data::template::ItemTemplate {
                item_id,
                name: name.into(),
                kind: data::item_data::kinds::ItemKind::Etc,
                body_part: 0,
                is_stackable,
                type1: 4,
                type2: if is_quest_item { 3 } else { 5 },
                is_quest_item,
                ..data::item_data::template::ItemTemplate::for_test()
            });
    }
    for npc_id in [20120i32, 20517] {
        let mut t = data::npc_data::default_template(npc_id);
        t.type_name = "Monster".into();
        t.level = 5;
        t.base_hp_max = 100.0;
        t.base_mp_max = 30.0;
        world.data.npc_data.insert_for_test(t);
    }
    (world, db_rx, link_rx)
}

/// A stand-in passive clan skill (e.g. Clan Body 370) for the clan-skill tests:
/// a passive with one flat +PAtk stat effect, so applying it both lands a
/// passive buff and (via the shared pipeline) moves a supported stat.
fn passive_clan_test_skill(id: i32) -> Skill {
    use data::model::skill::effects::{SkillEffect, StatModifierEffect};
    use data::model::stats::{Stat, StatModifierType};
    Skill {
        effect_names: Vec::new(),
        self_continuous: false,
        synergy: false,
        not_broadcastable: false,
        necessary_toggle: false,
        attach_toggle_group_id: -1,
        attach_skills: Vec::new(),
        fly: None,
        basic_property: model::skill::BasicProperty::None,
        conditions: Vec::new(),
        target_conditions: Vec::new(),
        passive_conditions: Vec::new(),
        without_action: false,
        is_suicide_attack: false,
        is_mentoring: false,
        is_recovery_herb: false,
        icon: String::from("icon.skill0000"),
        trait_type: model::skill::traits::TraitType::None,
        static_reuse: false,
        item_consume_id: 0,
        item_consume_count: 0,
        id,
        level: 1,
        name: format!("Clan Skill {id}"),
        display_id: None,
        operate_type: OperateType::Passive,
        is_continuous: false,
        target_type: TargetType::Self_,
        magic_type: 2,
        magic_level: 0,
        effect_point: 0,
        blocked_in_olympiad: false,
        cast_range: 0,
        effect_range: 0,
        hit_time: 0,
        next_action: Default::default(),
        abnormal_resists: Vec::new(),
        hit_cancel_time: 0.0,
        cool_time: 0,
        reuse_delay: 0,
        reuse_delay_group: -1,
        mp_consume: 0,
        mp_initial_consume: 0,
        hp_consume: 0,
        abnormal_time: 0,
        abnormal_level: 0,
        abnormal_type: "NONE".into(),
        activate_rate: -1,
        lvl_bonus_rate: 0,
        magic_critical_rate: 0.0,
        over_hit: false,
        soul_max_consume_count: 0,
        is_triggered_skill: false,
        charge_consume_count: 0,
        abnormal_visuals: Vec::new(),
        toggle_group_id: 0,
        affect_scope: AffectScope::Single,
        affect_object: AffectObject::All,
        affect_range: 0,
        affect_limit: (0, 0),
        fan_range: [0; 4],
        attribute_type: None,
        sub_level: 0,
        attribute_value: 0,
        end_effects: Vec::new(),
        start_effects: Vec::new(),
        channeling_effects: Vec::new(),
        mp_per_channeling: 0,
        channeling_skill_id: 0,
        channeling_tick_ms: 0,
        channeling_start_ms: 0,
        can_be_dispelled: true,
        is_debuff: false,
        excluded_from_check: false,
        shared_with_summon: true,
        stay_after_death: false,
        delete_abnormal_on_leave: false,
        can_cast_while_disabled: false,
        removed_on_damage: false,
        removed_on_any_action_except_move: false,
        abnormal_instant: false,
        irreplaceable_buff: false,
        subordination_abnormal_type: "NONE".into(),
        fame_point_consume: 0,
        clan_rep_consume: 0,
        block_action_use_skill: false,
        display_in_list: true,
        hiding_messages: false,
        operate_code: String::new(),
        self_effects: Vec::new(),
        pve_effects: Vec::new(),
        pvp_effects: Vec::new(),
        effects: vec![SkillEffect::StatModifier(StatModifierEffect {
            stat: Stat::PhysicalAttack,
            mode: StatModifierType::Diff,
            amount: 10.0,
            armor_condition: 0,
            weapon_condition: 0,
            qualifier: None,
            two_handed: false,
            hp_percent: 0,
        })],
    }
}

/// A stand-in for `CommonSkill.CLAN_ADVENT` (skill 19009 lv.1). The real skill
/// lives in the dist `stats/skills` set, which the synthetic test `SkillData`
/// doesn't load — register this so the clan login/logout path has something to
/// apply. Permanent (`abnormal_time = -1`), one +5% PAtk stat modifier standing
/// in for the full six-effect aura.
fn clan_advent_test_skill() -> Skill {
    use data::model::skill::effects::{SkillEffect, StatModifierEffect};
    use data::model::stats::{Stat, StatModifierType};
    Skill {
        effect_names: Vec::new(),
        self_continuous: false,
        synergy: false,
        not_broadcastable: false,
        necessary_toggle: false,
        attach_toggle_group_id: -1,
        attach_skills: Vec::new(),
        fly: None,
        basic_property: model::skill::BasicProperty::None,
        conditions: Vec::new(),
        target_conditions: Vec::new(),
        passive_conditions: Vec::new(),
        without_action: false,
        is_suicide_attack: false,
        is_mentoring: false,
        is_recovery_herb: false,
        icon: String::from("icon.skill0000"),
        trait_type: model::skill::traits::TraitType::None,
        static_reuse: false,
        item_consume_id: 0,
        item_consume_count: 0,
        id: 19009,
        level: 1,
        name: "Clan Advent".into(),
        display_id: None,
        operate_type: OperateType::Other,
        is_continuous: false,
        target_type: TargetType::Self_,
        magic_type: 2,
        magic_level: 0,
        effect_point: 100,
        blocked_in_olympiad: false,
        cast_range: 0,
        effect_range: 0,
        hit_time: 0,
        next_action: Default::default(),
        abnormal_resists: Vec::new(),
        hit_cancel_time: 0.0,
        cool_time: 0,
        reuse_delay: 0,
        reuse_delay_group: -1,
        mp_consume: 0,
        mp_initial_consume: 0,
        hp_consume: 0,
        abnormal_time: -1,
        abnormal_level: 1,
        abnormal_type: "CLAN_ADVENT".into(),
        activate_rate: -1,
        lvl_bonus_rate: 0,
        magic_critical_rate: 0.0,
        over_hit: false,
        soul_max_consume_count: 0,
        is_triggered_skill: false,
        charge_consume_count: 0,
        abnormal_visuals: Vec::new(),
        toggle_group_id: 0,
        affect_scope: AffectScope::Single,
        affect_object: AffectObject::All,
        affect_range: 0,
        affect_limit: (0, 0),
        fan_range: [0; 4],
        attribute_type: None,
        sub_level: 0,
        attribute_value: 0,
        end_effects: Vec::new(),
        start_effects: Vec::new(),
        channeling_effects: Vec::new(),
        mp_per_channeling: 0,
        channeling_skill_id: 0,
        channeling_tick_ms: 0,
        channeling_start_ms: 0,
        can_be_dispelled: true,
        is_debuff: false,
        excluded_from_check: false,
        shared_with_summon: true,
        stay_after_death: false,
        delete_abnormal_on_leave: false,
        can_cast_while_disabled: false,
        removed_on_damage: false,
        removed_on_any_action_except_move: false,
        abnormal_instant: false,
        irreplaceable_buff: false,
        subordination_abnormal_type: "NONE".into(),
        fame_point_consume: 0,
        clan_rep_consume: 0,
        block_action_use_skill: false,
        display_in_list: true,
        hiding_messages: false,
        operate_code: String::new(),
        self_effects: Vec::new(),
        pve_effects: Vec::new(),
        pvp_effects: Vec::new(),
        effects: vec![SkillEffect::StatModifier(StatModifierEffect {
            stat: Stat::PhysicalAttack,
            mode: StatModifierType::Per,
            amount: 5.0,
            armor_condition: 0,
            weapon_condition: 0,
            qualifier: None,
            two_handed: false,
            hp_percent: 0,
        })],
    }
}

/// Decode a `PlaySound` (0x9E) packet's sound-file string.
fn play_sound_name(pkt: &[u8]) -> Option<String> {
    if pkt[0] != server_packets::opcodes::PLAY_SOUND {
        return None;
    }
    let mut r = commons::network::PacketReader::new(&pkt[1..]);
    r.read_i32()?;
    r.read_string()
}

fn sound_names(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| play_sound_name(p)).collect()
}

/// True if `pkt` is the `EX` packet carrying sub-opcode `sub` — the EX-family
/// sibling of [`is_for`]. A packet too short to carry one is not a match,
/// rather than a panic.
fn is_ex(pkt: &[u8], sub: i16) -> bool {
    pkt.len() >= 3
        && pkt[0] == server_packets::opcodes::EX
        && i16::from_le_bytes([pkt[1], pkt[2]]) == sub
}

/// Whether a datapack file ships. Named so the dist-coverage assertions read
/// as claims about the datapack rather than as filesystem calls; `path` is a
/// full path, usually built from a test's `DIST` constant.
fn ships(path: &str) -> bool {
    std::path::Path::new(path).exists()
}

/// The html of an `ExNpcQuestHtmlMessage` — the quest window a `.htm` quest
/// page ships as, where a `.html` one rides a plain `NpcHtmlMessage` (see
/// [`decode_npc_html`]). `None` for any other packet.
fn decode_quest_html(pkt: &[u8]) -> Option<String> {
    if !is_ex(pkt, server_packets::opcodes::EX_NPC_QUEST_HTML_MESSAGE) {
        return None;
    }
    let mut r = commons::network::PacketReader::new(&pkt[3..]);
    r.read_i32()?;
    r.read_string()
}

/// The html of whichever packet carried it — a `.html` page rides
/// `NpcHtmlMessage`, a `.htm` one the quest window — so a test that only cares
/// *what* was said can ask once instead of branching on the wrapper.
///
/// The `EX` branch reads the body of **any** extended packet as
/// `(sub-opcode, npc oid, string)`, which is what the call sites this replaced
/// did; [`decode_quest_html`] is the strict form that checks the sub-opcode.
fn decode_any_html(pkt: &[u8]) -> Option<String> {
    decode_npc_html(pkt).or_else(|| decode_quest_html(pkt))
}

/// The first html of either kind waiting on `rx` — [`served_html`] that also
/// takes the quest window.
fn served_any_html(rx: &mut UnboundedReceiver<bytes::Bytes>) -> Option<String> {
    drain(rx).iter().find_map(|p| decode_any_html(p))
}

/// [`served_any_html`], empty when none was sent.
fn any_html(rx: &mut UnboundedReceiver<bytes::Bytes>) -> String {
    served_any_html(rx).unwrap_or_default()
}

/// The first `NpcHtmlMessage` on `rx` read as text the crude way: the whole
/// packet taken as UTF-8 with the zero bytes dropped, which leaves the UTF-16LE
/// body readable behind a few junk characters from the header. Only good for
/// `contains` checks — [`served_html`] is the proper decode.
fn raw_html(rx: &mut UnboundedReceiver<bytes::Bytes>) -> Option<String> {
    drain(rx)
        .into_iter()
        .find(|p| p[0] == server_packets::opcodes::NPC_HTML_MESSAGE)
        .map(|p| String::from_utf8_lossy(&p).replace('\0', ""))
}

/// The first quest-window html waiting on `rx`, empty when none was sent —
/// [`served_html`]'s counterpart for the quest window. Drains the queue.
fn quest_html(rx: &mut UnboundedReceiver<bytes::Bytes>) -> String {
    drain(rx)
        .iter()
        .find_map(|p| decode_quest_html(p))
        .unwrap_or_default()
}

fn decode_npc_html(pkt: &[u8]) -> Option<String> {
    if pkt[0] != server_packets::opcodes::NPC_HTML_MESSAGE {
        return None;
    }
    let mut r = commons::network::PacketReader::new(&pkt[1..]);
    r.read_i32()?;
    r.read_string()
}

/// A synthetic zone cuboid registered into `world.data.zone_data`.
fn insert_zone(
    world: &mut World,
    kind: data::zone_data::ZoneKind,
    x1: i32,
    x2: i32,
    y1: i32,
    y2: i32,
) {
    world.data.zone_data.insert(data::zone_data::Zone {
        id: 0,
        name: format!("test_{kind:?}"),
        kind,
        territory: Territory {
            form: data::spawn_data::ZoneForm::Cuboid { x1, x2, y1, y2 },
            min_z: -1000,
            max_z: 1000,
        },
        castle_id: 0,
        clan_hall_id: 0,
        effect: None,
        damage: None,
        swamp: None,
        condition: None,
        mother_tree: None,
        sayune_map_id: -1,
        sayune_shut: false,
        rules: Default::default(),
        teleport: None,
    });
}

/// Write a flat stat modifier onto `object_id` — the `add` map
/// `StatModifiers` keeps, as a landed buff would. A no-op when the object has
/// no modifiers component, which in these fixtures means it was never spawned.
fn set_add_modifier(world: &mut World, object_id: i32, stat: Stat, value: f64) {
    if let Some(m) = world
        .objects
        .get_component_mut::<model::components::stats::StatModifiers>(&object_id)
    {
        m.add.insert(stat, value);
    }
}

/// [`set_add_modifier`] for the multiplicative `mul` map.
fn set_mul_modifier(world: &mut World, object_id: i32, stat: Stat, value: f64) {
    if let Some(m) = world
        .objects
        .get_component_mut::<model::components::stats::StatModifiers>(&object_id)
    {
        m.mul.insert(stat, value);
    }
}

/// Stack a multiplier onto whatever `stat` already carries in the `mul` map
/// (identity 1.0) — what a second buff of the same kind does, rather than
/// replacing the first like [`set_mul_modifier`].
fn stack_mul_modifier(world: &mut World, object_id: i32, stat: Stat, factor: f64) {
    if let Some(m) = world
        .objects
        .get_component_mut::<model::components::stats::StatModifiers>(&object_id)
    {
        *m.mul.entry(stat).or_insert(1.0) *= factor;
    }
}

/// Set a spawned player's level in place, leaving everything else alone. The
/// tolerant `if let` is the shape every call site already used: the player is
/// always spawned first, so a miss would mean a broken fixture, not a case to
/// handle.
fn set_level(world: &mut World, object_id: i32, level: i32) {
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.level = level;
    }
}

/// A dist html page as the server would serve it: read from the datapack under
/// [`data::DIST_GAME`], run through the same strip `HtmCache.loadFile`
/// applies, with `%objectId%` resolved to `object_id`. Comparing against the
/// raw file would fail on the comments and whitespace the cache removes, and
/// asserting "non-empty" would happily accept the *wrong* page.
fn dist_page(relative: &str, object_id: i32) -> String {
    let path = format!("{}{relative}", data::DIST_GAME);
    let raw = std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("dist page {path}"));
    data::htm_cache::strip_htm(&raw).replace("%objectId%", &object_id.to_string())
}

/// Retune a spawned player's level and race in place, leaving the class as
/// spawned — the setup every race-gated dialogue test needs.
fn set_level_race(world: &mut World, object_id: i32, level: i32, race: i32) {
    let p = world
        .objects
        .get_component_mut::<Player>(&object_id)
        .unwrap();
    p.level = level;
    p.race = race;
}

/// Level and class, with `base_class_id` following `class_id` — every caller
/// that sets one sets the other. Race is left as spawned.
fn set_level_class(world: &mut World, object_id: i32, level: i32, class_id: i32) {
    let p = world
        .objects
        .get_component_mut::<Player>(&object_id)
        .unwrap();
    p.level = level;
    p.class_id = class_id;
    p.base_class_id = class_id;
}

/// Level, race and class together — the class-quest / class-transfer setup.
fn set_level_race_class(world: &mut World, object_id: i32, level: i32, race: i32, class_id: i32) {
    set_level_race(world, object_id, level, race);
    set_level_class(world, object_id, level, class_id);
}

/// A `clan_members` roster row: level 1, no title, main pledge, power grade 5
/// (Java's "new member"). A test that cares about rank or level overrides it —
/// `ClanMember { level: 40, ..clan_member(id, "Lordy") }`.
fn clan_member(char_id: i32, name: &str) -> model::clan::ClanMember {
    model::clan::ClanMember {
        char_id,
        name: name.into(),
        level: 1,
        class_id: 0,
        sex: 0,
        race: 0,
        power_grade: 5,
        title: String::new(),
        pledge_type: 0,
        apprentice: 0,
        sponsor: 0,
        contribution: Default::default(),
    }
}

/// The same row under the conventional `P<id>` test name.
fn clan_member_p(char_id: i32) -> model::clan::ClanMember {
    clan_member(char_id, &format!("P{char_id}"))
}

/// A clan leader's roster row — Java's power grade 1, and level 40 so the
/// clan-level and siege gates every caller of this is testing are satisfied.
fn clan_leader(char_id: i32) -> model::clan::ClanMember {
    model::clan::ClanMember {
        level: 40,
        power_grade: 1,
        ..clan_member_p(char_id)
    }
}

/// A `castle` row as the DB hands one back for an unclaimed castle: no crest,
/// no tickets placed, no siege hour booked, empty treasury. A test that cares
/// about one of those overrides it — `Castle { side: …, ..castle_row(1, "X") }`.
fn castle_row(id: i32, name: &str) -> model::castle::Castle {
    model::castle::Castle {
        id,
        name: name.into(),
        side: model::castle::CastleSide::Neutral,
        show_npc_crest: false,
        ticket_buy_count: 0,
        first_mid_victory: false,
        time_registration_over: true,
        siege_time_registration_end: 0,
        siege_date: 0,
        treasury: 0,
    }
}

/// A synthetic siege-zone cuboid tied to `castle_id`.
/// A fresh siege for `castle_id` with one attacker registered — `startSiege`
/// calls off a siege nobody signed up to attack, so a fixture that wants one
/// running needs a challenger. The clan has no row: it is only a name on the
/// roster.
fn siege_with_attacker(castle_id: i32) -> data::model::siege::Siege {
    let mut siege = data::model::siege::Siege::new(castle_id);
    siege.add_clan(
        SIEGE_FIXTURE_ATTACKER,
        data::model::siege::SiegeClanType::Attacker,
    );
    siege
}

/// The roster-only attacker clan of [`siege_with_attacker`].
const SIEGE_FIXTURE_ATTACKER: i32 = 999_001;

fn insert_siege_zone(world: &mut World, castle_id: i32, x1: i32, x2: i32, y1: i32, y2: i32) {
    world.data.zone_data.insert(data::zone_data::Zone {
        id: 0,
        name: format!("test_siege_{castle_id}"),
        kind: data::zone_data::ZoneKind::Siege,
        territory: Territory {
            form: data::spawn_data::ZoneForm::Cuboid { x1, x2, y1, y2 },
            min_z: -1000,
            max_z: 1000,
        },
        castle_id,
        clan_hall_id: 0,
        effect: None,
        damage: None,
        swamp: None,
        condition: None,
        mother_tree: None,
        sayune_map_id: -1,
        sayune_shut: false,
        rules: Default::default(),
        teleport: None,
    });
}

/// The `HqZone` patch an attacker must stand in to plant a base camp
/// (`castle_hq.xml`). Siege fixtures that build a headquarters need one.
fn insert_hq_zone(world: &mut World, castle_id: i32, x1: i32, x2: i32, y1: i32, y2: i32) {
    world.data.zone_data.insert(data::zone_data::Zone {
        id: 0,
        name: format!("test_hq_{castle_id}"),
        kind: data::zone_data::ZoneKind::Hq,
        territory: Territory {
            form: data::spawn_data::ZoneForm::Cuboid { x1, x2, y1, y2 },
            min_z: -1000,
            max_z: 1000,
        },
        castle_id,
        clan_hall_id: 0,
        effect: None,
        damage: None,
        swamp: None,
        condition: None,
        mother_tree: None,
        sayune_map_id: -1,
        sayune_shut: false,
        rules: Default::default(),
        teleport: None,
    });
}

fn compass_code(pkt: &[u8]) -> Option<i32> {
    (pkt[0] == server_packets::opcodes::EX
        && i16::from_le_bytes(pkt[1..3].try_into().unwrap())
            == server_packets::opcodes::EX_SET_COMPASS_ZONE_CODE)
        .then(|| i32::from_le_bytes(pkt[3..7].try_into().unwrap()))
}

fn test_door(
    door_id: i32,
    method: data::door_data::DoorOpenMethod,
) -> data::door_data::DoorTemplate {
    data::door_data::DoorTemplate {
        id: door_id,
        name: "test_door".into(),
        // A thin wall crossing the x axis at x≈100, like the geo unit tests.
        node_x: [98, 102, 102, 98],
        node_y: [-50, -50, 50, 50],
        node_z: -100,
        height: 200,
        collision_radius: 20,
        check_collision: true,
        x: 100,
        y: 0,
        z: -100,
        hp_max: 1000,
        p_def: 100,
        m_def: 100,
        targetable: false,
        // `DoorTemplate`'s default: a door that shows its HP, which
        // `Door.isAutoAttackable` wants of a siege gate.
        show_hp: true,
        open_by_default: false,
        open_method: method,
        open_time: 3,
        close_time: 2,
        random_time: 0,
        is_wall: false,
    }
}

fn is_static_object_info(p: &[u8]) -> bool {
    p[0] == server_packets::opcodes::STATIC_OBJECT
}

fn is_door_status(p: &[u8]) -> bool {
    p[0] == server_packets::opcodes::DOOR_STATUS_UPDATE
}

/// The "isClosed" int of either door packet (offsets: StaticObjectInfo has
/// it at byte 1+4*5, DoorStatusUpdate at 1+4).
fn door_packet_closed(p: &[u8]) -> i32 {
    let off = if is_static_object_info(p) {
        1 + 4 * 5
    } else {
        1 + 4
    };
    i32::from_le_bytes(p[off..off + 4].try_into().unwrap())
}

fn buy_body(list_id: i32, lines: &[(i32, i64)]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(list_id);
    w.write_i32(lines.len() as i32);
    for &(item_id, count) in lines {
        w.write_i32(item_id);
        w.write_i64(count);
    }
    w.into_bytes()
}

fn sell_body(list_id: i32, lines: &[(i32, i32, i64)]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(list_id);
    w.write_i32(lines.len() as i32);
    for &(object_id, item_id, count) in lines {
        w.write_i32(object_id);
        w.write_i32(item_id);
        w.write_i64(count);
    }
    w.into_bytes()
}

/// `RequestRefundItem` ex-packet body (after the sub-opcode).
fn refund_body(list_id: i32, indexes: &[i32]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(list_id);
    w.write_i32(indexes.len() as i32);
    for &idx in indexes {
        w.write_i32(idx);
    }
    w.into_bytes()
}

/// A merchant + a two-product buylist on top of `quest_test_world`; the
/// player holds 1000 adena and targets the merchant.
fn shop_world() -> (World, db::CmdRx, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, db_rx, _link_rx) = quest_test_world();
    // A stackable potion the shop sells in bulk.
    world
        .data
        .item_data
        .insert_for_test(data::item_data::template::ItemTemplate {
            item_id: 1061,
            name: "Greater Healing Potion".into(),
            kind: data::item_data::kinds::ItemKind::Etc,
            body_part: 0,
            is_stackable: true,
            type1: 4,
            type2: 5,
            is_quest_item: false,
            ..data::item_data::template::ItemTemplate::for_test()
        });
    world
        .data
        .buy_lists
        .insert_for_test(data::buy_list_data::BuyList {
            list_id: 3,
            npcs: vec![30001],
            products: vec![
                data::buy_list_data::Product::unlimited(41, 100, 0),
                data::buy_list_data::Product::unlimited(1061, 10, 0),
            ],
        });
    add_test_npc(&mut world, NPC_OID, 30001, "Merchant", 5, 100, 0, 0);
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    inventory::add_inventory_item(&mut world, 3001, 57, 1000);
    handle_action(&mut world, 1, &action_body(NPC_OID, 0));
    drain(&mut rx);
    (world, db_rx, rx)
}

fn adena_of(world: &World, oid: i32) -> i64 {
    world
        .objects
        .get_component::<Inventory>(&oid)
        .unwrap()
        .adena()
}

/// `oid`'s first inventory row holding `item_id`, for the tests that want a
/// field other than the object id — or that assert the row is gone.
fn inv_item(world: &World, oid: i32, item_id: i32) -> Option<&model::inventory::ItemInstance> {
    world
        .objects
        .get_component::<Inventory>(&oid)?
        .items()
        .iter()
        .find(|it| it.item_id == item_id)
}

/// The object id of `oid`'s first `item_id` — the handle item packets are
/// addressed by. Panics when it is absent: a test reaching for the id has
/// already put the item there.
fn item_oid(world: &World, oid: i32, item_id: i32) -> i32 {
    inv_item(world, oid, item_id)
        .unwrap_or_else(|| panic!("{oid} has no item {item_id} to take an object id from"))
        .object_id
}

fn count_of_item(world: &World, oid: i32, item_id: i32) -> i64 {
    world
        .objects
        .get_component::<Inventory>(&oid)
        .unwrap()
        .items()
        .iter()
        .filter(|i| i.item_id == item_id)
        .map(|i| i.count)
        .sum()
}

/// Register extra quest-item templates on top of `quest_test_world`.
fn add_quest_items(world: &mut World, ids: &[(i32, &str, bool)]) {
    for &(item_id, name, is_quest_item) in ids {
        world
            .data
            .item_data
            .insert_for_test(data::item_data::template::ItemTemplate {
                item_id,
                name: name.into(),
                kind: data::item_data::kinds::ItemKind::Etc,
                body_part: 0,
                is_stackable: true,
                type1: 4,
                type2: if is_quest_item { 3 } else { 5 },
                is_quest_item,
                ..data::item_data::template::ItemTemplate::for_test()
            });
    }
}

/// Register a stackable shot item with a specific `ItemHandler` (e.g. a fishing
/// shot) and a `default_action`.
fn add_shot_item(
    world: &mut World,
    item_id: i32,
    name: &str,
    handler: data::item_data::kinds::ItemHandler,
    default_action: data::item_data::kinds::ActionType,
) {
    world
        .data
        .item_data
        .insert_for_test(data::item_data::template::ItemTemplate {
            default_action,
            item_id,
            name: name.into(),
            kind: data::item_data::kinds::ItemKind::Etc,
            body_part: 0,
            is_stackable: true,
            type1: 4,
            type2: 5,
            is_quest_item: false,
            handler,
            ..data::item_data::template::ItemTemplate::for_test()
        });
}

/// `player`'s entry for `quest`, if they have one — the lookup the questions
/// below all start from. `None` when they never started it: no `Quests`
/// component, or no entry for the id.
fn quest_of<'a>(
    world: &'a World,
    player: i32,
    quest: &str,
) -> Option<&'a model::quest::QuestState> {
    world
        .objects
        .get_component::<model::components::social::Quests>(&player)
        .and_then(|q| q.0.get(quest))
}

/// Whether `player` has `quest` marked completed.
fn quest_completed(world: &World, player: i32, quest: &str) -> bool {
    quest_of(world, player, quest).is_some_and(|qs| qs.is_completed())
}

/// Whether `player` has `quest` STARTED — Java `QuestState.isStarted`.
fn quest_started(world: &World, player: i32, quest: &str) -> bool {
    quest_of(world, player, quest).is_some_and(|qs| qs.is_started())
}

/// A quest variable read as an int — `QuestState::get_int`, so a missing quest,
/// a missing var and an unparseable one all read 0.
fn quest_var_int(world: &World, player: i32, quest: &str, var: &str) -> i32 {
    quest_of(world, player, quest).map_or(0, |qs| qs.get_int(var))
}

/// The stored `state` byte of `player`'s `quest` (`model::quest::state::*`).
fn quest_state(world: &World, player: i32, quest: &str) -> Option<u8> {
    quest_of(world, player, quest).map(|qs| qs.state)
}

fn quest_cond(world: &World, player: i32, quest: &str) -> Option<i32> {
    world
        .objects
        .get_component::<model::components::social::Quests>(&player)
        .and_then(|q| q.0.get(quest).map(|qs| qs.cond()))
}

/// The enchant level of the item with `item_oid` in `owner`'s bag. `None` when
/// they carry no such item — which is distinct from carrying it at +0.
fn enchant_level(world: &World, owner: i32, item_oid: i32) -> Option<i32> {
    world
        .objects
        .get_component::<Inventory>(&owner)
        .and_then(|inv| inv.by_object_id(item_oid))
        .map(|it| it.enchant_level)
}

fn item_count(world: &World, player: i32, item_id: i32) -> i64 {
    world
        .objects
        .get_component::<Inventory>(&player)
        .unwrap()
        .count_of(item_id)
}

/// A `<set name="handler">` shot item template (soulshot/spiritshot).
fn shot_template(
    item_id: i32,
    grade: data::item_data::kinds::CrystalType,
    handler: data::item_data::kinds::ItemHandler,
    skill_id: i32,
) -> data::item_data::template::ItemTemplate {
    data::item_data::template::ItemTemplate {
        item_id,
        name: format!("shot{item_id}"),
        kind: data::item_data::kinds::ItemKind::Etc,
        crystal_type: grade,
        body_part: data::item_data::SLOT_NONE,
        is_stackable: true,
        is_quest_item: false,
        handler,
        item_skills: vec![(skill_id, 1)],
        typed_skills: Vec::new(),
        equip_reuse_delay_ms: 0,
        reuse_delay: 0,
        shared_reuse_group: 0,
        enchant_options: Default::default(),
        is_appearanceable: false,
        ..data::item_data::template::ItemTemplate::for_test()
    }
}

/// A graded weapon template that consumes `ss`/`sps` shots per charge.
fn shot_weapon(
    world: &mut World,
    item_id: i32,
    grade: data::item_data::kinds::CrystalType,
    ss: i32,
    sps: i32,
) {
    world
        .data
        .item_data
        .insert_for_test(data::item_data::template::ItemTemplate {
            item_id,
            name: format!("weapon{item_id}"),
            kind: data::item_data::kinds::ItemKind::Weapon,
            crystal_type: grade,
            body_part: data::item_data::SLOT_R_HAND,
            is_stackable: false,
            is_quest_item: false,
            ..data::item_data::template::ItemTemplate::for_test()
        });
    world
        .data
        .item_data
        .set_weapon_shots_for_test(item_id, ss, sps);
}

/// Equip a freshly granted item and return its object id.
fn grant_and_equip(world: &mut World, player_oid: i32, client_id: u32, item_id: i32) -> i32 {
    let oid = inventory::add_inventory_item(world, player_oid, item_id, 1).unwrap()[0];
    items::use_equipable_item(world, client_id, player_oid, oid);
    oid
}

/// A datapack-backed world (real `AdminData`) so `is_gm`/access gating and the
/// name colors resolve; the synthetic `test_world` otherwise loads empty admin.
pub(crate) fn admin_world() -> (
    World,
    db::CmdTx,
    db::CmdRx,
    UnboundedReceiver<LoginLinkCommand>,
) {
    let (mut world, db_tx, db_rx, link_rx) = test_world();
    world.data.admin = data::AdminData::load_from(data::DIST_GAME).into();
    (world, db_tx, db_rx, link_rx)
}

/// Like [`ingame_player`] but with a chosen access level (0 = user).
fn ingame_player_access(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    access_level: i32,
) -> UnboundedReceiver<bytes::Bytes> {
    let mut chr = dummy_char(object_id, &format!("P{object_id}"));
    chr.access_level = access_level;
    let bundle = Player::from_char(&world.data, &chr);
    ingame_bundle(world, client_id, vec![], bundle)
}

/// `SendBypassBuildCmd` (0x74) body — the raw `//command` text (no `admin_`).
fn build_cmd_body(command: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_string(command);
    w.into_bytes()
}

fn count_system_messages(pkts: &[Vec<u8>]) -> usize {
    pkts.iter()
        .filter(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE)
        .count()
}

fn dlg_answer_body(message_id: i32, answer: i32, requester_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(message_id);
    w.write_i32(answer);
    w.write_i32(requester_id);
    w.into_bytes()
}

/// The text of an `S1_2` SystemMessage (id 1983) — how `sendMessage` reaches
/// the client, and the only way to read a GM command's own feedback in a test.
fn system_message_text(pkt: &[u8]) -> Option<String> {
    if pkt[0] != server_packets::opcodes::SYSTEM_MESSAGE
        || pkt.len() < 5
        || i16::from_le_bytes([pkt[1], pkt[2]]) != server_packets::sm_ids::S1_2
    {
        return None;
    }
    // count(1) + type(1) then a UTF-16LE, NUL-terminated string.
    let body = &pkt[5..];
    let units: Vec<u16> = body
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&u| u != 0)
        .collect();
    Some(String::from_utf16_lossy(&units))
}

/// `true` if any packet is a SystemMessage with the given id.
fn has_system_message(pkts: &[Vec<u8>], id: i16) -> bool {
    pkts.iter().any(|p| {
        p[0] == server_packets::opcodes::SYSTEM_MESSAGE
            && p.len() >= 3
            && i16::from_le_bytes([p[1], p[2]]) == id
    })
}

/// The effect count in an `ExUserInfoAbnormalVisualEffect` packet (0xFE:0x158),
/// or `None` if not present. Layout: opcode(1)+sub(2)+objId(4)+transform(4)+count(4).
fn ave_effect_count(pkts: &[Vec<u8>]) -> Option<i32> {
    pkts.iter()
        .find(|p| {
            p[0] == server_packets::opcodes::EX
                && p.len() >= 15
                && i16::from_le_bytes([p[1], p[2]])
                    == server_packets::opcodes::EX_USER_INFO_ABNORMAL_VISUAL_EFFECT
        })
        .map(|p| i32::from_le_bytes([p[11], p[12], p[13], p[14]]))
}

/// The `EtcStatusUpdate` mask byte (0xF9), or `None` if not present. The mask
/// is the packet's last byte; bit 0x01 = message-refusal / silence.
fn etc_status_mask(pkts: &[Vec<u8>]) -> Option<u8> {
    pkts.iter().find(|p| p[0] == 0xF9).map(|p| p[p.len() - 1])
}

/// Build a `//command` (SendBypassBuildCmd) packet from a full command line.
fn build_admin(command_line: &str) -> Vec<u8> {
    [
        vec![cop::SEND_BYPASS_BUILD_CMD],
        build_cmd_body(command_line),
    ]
    .concat()
}

fn contains_utf16(pkt: &[u8], needle: &str) -> bool {
    let n: Vec<u8> = needle
        .encode_utf16()
        .flat_map(|u| u.to_le_bytes())
        .collect();
    pkt.windows(n.len()).any(|w| w == n)
}

fn user_cmd_body(id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(id);
    w.into_bytes()
}

/// Wednesday 2026-01-07, 12:00 UTC — deliberately outside the Mon/Tue
/// 20:00–24:00 half-price window, so a fee assertion means the same thing
/// whenever the suite runs. `the_monday_tuesday_evening_window_halves_the_fee`
/// covers the discounted side by calling `is_half_price_window` directly.
pub(crate) const FULL_PRICE_CLOCK: i64 = 1_767_787_200_000;

/// A Teleporter NPC (template 30001) with one NORMAL destination charging
/// 9400 adena, `MaxFreeTeleportLevel = 40` (this dist), and a player holding
/// `adena` at (0,0) who already clicked the gatekeeper.
fn teleporter_world(adena: i64) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.cfg.character.max_free_teleport_level = 40;
    // Pin the clock. `TeleportHolder.calculateFee` halves the price from 20:00
    // on Mondays and Tuesdays, so a test asserting a fee against the *real*
    // clock passes for ~160 hours a week and fails for the other 8. That is a
    // flake on a schedule, which is worse than a random one: it reproduces for
    // everyone at once and so reads as a genuinely broken build. These three
    // were failing on `main` for exactly that reason when this was written.
    world.forced_now_millis = Some(FULL_PRICE_CLOCK);
    world.id_pool = 0x5000_0000..0x5000_0100; // item oids for the seeded adena
    // Adena template so `add_inventory_item`/`take_items` can stack it.
    insert_adena_template(&mut world);
    world.data.teleporters.insert_for_test(
        30001,
        data::teleporter_data::TeleportHolder {
            name: "NORMAL".into(),
            teleport_type: data::teleporter_data::TeleportType::Normal,
            locations: vec![data::teleporter_data::TeleportLocation {
                x: 1000,
                y: 2000,
                z: -30,
                name: None,
                npc_string_id: 1010004,
                fee_id: 57,
                fee_count: 9400,
                castle_ids: Vec::new(),
            }],
        },
    );
    add_test_npc(&mut world, NPC_OID, 30001, "Teleporter", 70, 100, 0, 0);
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    if adena > 0 {
        inventory::add_inventory_item(&mut world, 3001, 57, adena);
    }
    drain(&mut rx);
    (world, rx)
}

/// Switch off a caster's random-damage spread (`Stat.RANDOM_DAMAGE`, 10 on
/// every class template). Java multiplies both swings **and** nukes by
/// `1 + Rnd.get(-r, r)/100`, so any test that compares two hits has to remove
/// it or compare a distribution.
fn zero_random_damage(world: &mut World, oid: i32) {
    if let Some(cs) = world.objects.get_component_mut::<CombatStats>(&oid) {
        cs.random_dmg = 0;
    }
}

/// Build a template with the two phase groups, both `spawnByDefault=false`.
fn day_night_test_template(day_npc: i32, night_npc: i32) -> SpawnTemplate {
    let line = |npc_id: i32| NpcSpawnDef {
        npc_id,
        count: 1,
        loc: Some(data::spawn_data::FixedLoc {
            x: 100,
            y: 100,
            z: 0,
            heading: 0,
        }),
        respawn_secs: 60,
        respawn_random_secs: 0,
        chase_range: 0,
        db_save: false,
        locations: Vec::new(),
        minions: Vec::new(),
        parameters: Default::default(),
    };
    SpawnTemplate {
        file: "test/day-night.xml".to_string(),
        name: Some("test-day-night".to_string()),
        ai: Some("DayNightSpawns".to_string()),
        parameters: Default::default(),
        territories: Vec::new(),
        banned_territories: Vec::new(),
        groups: vec![
            SpawnGroup {
                name: Some("dayTime".to_string()),
                spawn_by_default: false,
                territories: Vec::new(),
                banned_territories: Vec::new(),
                npcs: vec![line(day_npc)],
            },
            SpawnGroup {
                name: Some("nightTime".to_string()),
                spawn_by_default: false,
                territories: Vec::new(),
                banned_territories: Vec::new(),
                npcs: vec![line(night_npc)],
            },
        ],
    }
}

// Helpers several test files used to carry their own copy of.

fn hp(world: &World, oid: i32) -> f64 {
    world.objects.get_component::<Vitals>(&oid).unwrap().cur_hp
}

fn effects_of(id: i32) -> Vec<data::model::skill::effects::SkillEffect> {
    dist::skills().get(id, 1).unwrap().effects.clone()
}

fn living(world: &World, npc: i32) -> Vec<i32> {
    let mut all = world.npcs_with_id(npc).to_vec();
    all.retain(|&o| !crate::game_loop::helpers::is_dead(world, o));
    all
}

fn event(world: &mut World, npc: i32, script: &str, event: &str) {
    handle_request_bypass_to_server(
        world,
        1,
        &bypass_body(&format!("npc_{npc}_Script {script} {event}")),
    );
}

fn mp_of(world: &World, oid: i32) -> f64 {
    world.objects.get_component::<Vitals>(&oid).unwrap().cur_mp
}

fn health(world: &World, npc: i32) -> f64 {
    let v = world.objects.get_component::<Vitals>(&npc).unwrap();
    v.cur_hp / f64::from(v.max_hp)
}

fn got(out: &[Vec<u8>], op: i16) -> bool {
    out.iter().any(|p| is_ex(p, op))
}

fn door_open(world: &World, id: i32, door: i32) -> bool {
    let doors = &world.instances.get(id).unwrap().doors;
    doors.iter().any(|oid| {
        world
            .objects
            .get_component::<model::door::Door>(oid)
            .is_some_and(|d| d.door_id == door)
            && world
                .objects
                .get_component::<data::model::components::space::InstanceDoorOpen>(oid)
                .is_some_and(|o| o.0)
    })
}

fn intention(world: &World, oid: i32) -> NpcIntention {
    world
        .objects
        .get_component::<NpcAi>(&oid)
        .unwrap()
        .intention
}

/// `RequestDropItem` body.
fn drop_packet_for(item_oid: i32, count: i64, x: i32, y: i32, z: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(cop::REQUEST_DROP_ITEM);
    w.write_i32(item_oid);
    w.write_i64(count);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.into_bytes()
}

fn pass(world: &mut World, seconds: u64) {
    for _ in 0..seconds {
        advance_world(world, 10);
    }
}

fn texts(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| system_message_text(p)).collect()
}

fn mark_dead(world: &mut World, oid: i32) {
    world
        .objects
        .get_component_mut::<Vitals>(&oid)
        .unwrap()
        .dead = true;
}

fn talk(world: &mut World, npc: i32, quest: &str) {
    handle_request_bypass_to_server(world, 1, &bypass_body(&format!("npc_{npc}_Script {quest}")));
}

fn says(out: &[Vec<u8>], npc_string: i32) -> bool {
    let id = npc_string.to_le_bytes();
    out.iter().any(|p| p.windows(4).any(|w| w == id))
}

fn say(world: &mut World, text: &str) {
    on_packet(
        world,
        1,
        [vec![cop::SAY2], say2_body(text, 0, None)].concat(),
    );
}

/// The instance's living NPCs with `npc_id`.
fn alive(world: &World, id: i32, npc_id: i32) -> Vec<i32> {
    world
        .instances
        .get(id)
        .unwrap()
        .npcs
        .iter()
        .copied()
        .filter(|oid| game_loop::npc::npc_id_of(world, *oid) == Some(npc_id))
        .filter(|&oid| !game_loop::helpers::is_dead(world, oid))
        .collect()
}

fn status(world: &World, id: i32) -> i32 {
    world.instances.status(id)
}

fn pos(world: &World, oid: i32) -> (i32, i32) {
    let p = world.objects.get_component::<Position>(&oid).unwrap();
    (p.x, p.y)
}

/// `(id, progress, status)` rows of the first `ExPledgeMissionInfo`.
fn info(pkts: &[Vec<u8>]) -> Option<Vec<(i32, i32, u8)>> {
    let p = pkts
        .iter()
        .find(|p| is_ex(p, server_packets::opcodes::EX_PLEDGE_MISSION_INFO))?;
    let mut r = commons::network::PacketReader::new(&p[3..]);
    let n = r.read_i32()?;
    Some(
        (0..n)
            .map(|_| {
                (
                    r.read_i32().unwrap(),
                    r.read_i32().unwrap(),
                    r.read_u8().unwrap(),
                )
            })
            .collect(),
    )
}

fn ground_item_count(world: &World) -> usize {
    world.ground_item_regions.values().map(|v| v.len()).sum()
}

fn vitality_of(world: &World, oid: i32) -> i32 {
    world
        .objects
        .get_component::<Player>(&oid)
        .unwrap()
        .vitality_points
}

fn land(world: &mut World, caster: i32, target: i32, id: i32) {
    let skill = skill_by_id(world, id, 1).unwrap();
    effects::apply_skill_effects(world, caster, target, &skill);
}

fn advance_moving(world: &mut World, n: u64) {
    for _ in 0..n {
        world.tick += 1;
        apply_due_tasks(world);
        if world.tick.is_multiple_of(ai::NPC_THINK_PERIOD) {
            ai::npc_ai_tick(world);
        }
        visibility::movement_tick(world);
    }
}

/// A double click on the item.
fn use_item(world: &mut World, object_id: i32) {
    items::handle_use_item(world, 1, &use_item_body(object_id));
}

/// The NPCs of the instance with `npc_id` that are still in the world.
fn in_world(world: &World, id: i32, npc_id: i32) -> Vec<i32> {
    world
        .instances
        .get(id)
        .unwrap()
        .npcs
        .iter()
        .copied()
        .filter(|oid| game_loop::npc::npc_id_of(world, *oid) == Some(npc_id))
        .collect()
}

fn at(world: &World, oid: i32) -> (i32, i32, i32) {
    let p = world.objects.get_component::<Position>(&oid).unwrap();
    (p.x, p.y, p.z)
}

fn drop_packet(oid: i32, count: i64) -> Vec<u8> {
    let mut p = vec![network::client_packets::opcodes::REQUEST_DROP_ITEM];
    p.extend_from_slice(&oid.to_le_bytes());
    p.extend_from_slice(&count.to_le_bytes());
    for v in [1010i32, 1000, -3000] {
        p.extend_from_slice(&v.to_le_bytes());
    }
    p
}

fn stand_by(world: &mut World, player: i32, npc: i32) {
    let p = *world.objects.get_component::<Position>(&npc).unwrap();
    if let Some(me) = world.objects.get_component_mut::<Position>(&player) {
        (me.x, me.y, me.z) = (p.x + 50, p.y, p.z);
    }
}

fn class_id(world: &World, player: i32) -> i32 {
    world
        .objects
        .get_component::<Player>(&player)
        .unwrap()
        .class_id
}

fn player(world: &World, player: i32) -> &Player {
    world.objects.get_component::<Player>(&player).unwrap()
}

fn menu(world: &mut World, player: i32, npc: i32, ask: i32, reply: i32) {
    let row = format!("menu_select?ask={ask}&reply={reply}");
    crate::game_loop::quests::dispatch::notify_menu_select(world, 1, player, npc, &row);
}

fn first_talk(world: &mut World, player: i32, npc: i32) {
    let npc_id = game_loop::npc::npc_id_of(world, npc).unwrap();
    world
        .objects
        .add_components(&player, data::model::components::player::LastFolkNpc(npc));
    crate::game_loop::quests::notify_first_talk(world, 1, player, npc, npc_id);
}

fn slay(world: &mut World, player: i32, npc: i32) {
    game_loop::npc::death::npc_do_die(world, npc, player);
}

fn hit(world: &mut World, player: i32, npc: i32) {
    combat::npc_receive_damage(world, npc, player, 1.0, combat::DamageHit::default());
}

/// The player steps to `spot`, as a walk would end.
fn step(world: &mut World, player: i32, spot: (i32, i32, i32)) {
    set_position(world, player, spot);
    world.set_player_region(
        player,
        data::model::region::region_of(spot.0, spot.1, spot.2),
    );
    game_loop::space::zones::revalidate_zone(world, player, true);
}
