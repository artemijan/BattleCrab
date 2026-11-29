//! Game-loop integration tests. Shared fixtures/helpers live here; the
//! `#[test]` cases are split into topical submodules that `use super::*`.

use super::client::dispatch::*;
use super::client::lobby::*;
use super::combat::handle_attack_request;
use super::combat::target::*;
use super::net::*;
use super::skills::cast::*;
use super::skills::*;
use super::space::position::*;
use crate::data::spawn_data::{NpcSpawnDef, SpawnGroup, SpawnTemplate, Territory};
use crate::data::{GameData, MultisellData};
use crate::db::CharData;
use crate::db::DbEvent;
use crate::db::FriendInfo;
use crate::game_loop::character::inventory;
use crate::game_loop::combat::death::handle_request_restart_point;
use crate::game_loop::npc::ai;
use crate::game_loop::skills::skill_by_id;
use crate::game_loop::space::visibility;
use crate::game_loop::space::zones;
use crate::game_loop::tasks::apply_due_tasks;
use crate::game_loop::{combat, items};
use crate::geo::worker::PathRequest;
use crate::loginlink::LoginLinkCommand;
use crate::model::clan::Clan;
use crate::model::components::combat::{Casting, Intent, TargetRef};
use crate::model::components::player::{AdminFlags, LastFolkNpc};
use crate::model::components::player::{Macros, Shortcuts};
use crate::model::components::skills::{Buffs, Reuses, SkillBook};
use crate::model::components::social::Friends;
use crate::model::components::social::{PartyRef, PendingRequest};
use crate::model::components::space::{ClientPos, Movement, Position};
use crate::model::components::stats::{CombatStats, PlayerVitals, Speeds, Vitals};
use crate::model::formulas;
use crate::model::inventory::Inventory;
use crate::model::npc::{AggroList, NpcAi, NpcIntention};
use crate::model::party::LootRule;
use crate::model::shortcut::{Macro, MacroCmd, MacroType, Shortcut, ShortcutType};
use crate::model::skill::Skill;
use crate::model::skill::target::{AffectObject, AffectScope, OperateType, TargetType};
use crate::model::stats::Stat;
use crate::model::{Player, PlayerData};
use crate::network::client_packets::{self as cp, opcodes as cop};
use crate::network::server_packets;
use crate::session::{ClientSession, Session, SessionKey};
use crate::world::World;
use crate::{db, game_loop, model, session};
use commons::network::PacketWriter;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

mod abnormal_tests;
mod achievement_box_tests;
mod aden_lab_tests;
mod admin_tests;
mod affect_tests;
mod announcements_tests;
mod area_scripts_tests;
mod armor_bonus_tests;
mod armor_set_tests;
mod attendance_tests;
mod attribute_tests;
mod augment_skill_tests;
mod auth_guard_tests;
mod auto_play_tests;
mod auto_potions_tests;
mod baby_pets_tests;
mod balok_tests;
mod basic_property_tests;
mod beauty_tests;
mod block_list_tests;
mod boats_tests;
mod boss_respawn_tests;
mod boss_zone_tests;
mod bot_report_tests;
mod bypass_validation_tests;
mod bypass_verb_case_tests;
mod captcha_tests;
mod castle_treasury_tests;
mod castle_war_tests;
mod champion_tests;
mod character_config_tests;
mod character_style_tests;
mod chase_parity_tests;
mod chat_guard_tests;
mod chat_parity_tests;
mod clan_hall_tests;
mod clans_tests;
mod class_balance_tests;
mod class_change_tests;
mod collection_tests;
mod combat_flag_tests;
mod combat_tests;
mod command_channel_tests;
mod commission_tests;
mod community_board_tests;
mod compound_tests;
mod confuse_tests;
mod crafting_tests;
mod crit_damage_tests;
mod cruma_tower_tests;
mod ctf_tests;
mod cubic_tests;
mod cursed_weapon_tests;
mod custom_config_tests;
mod custom_loader_tests;
mod daily_mission_tests;
mod daily_tasks_tests;
mod damage_message_tests;
mod damage_meter_tests;
mod damage_swamp_tests;
mod death_buff_tests;
mod death_drop_tests;
mod defence_crit_tests;
mod dev_grid_config_tests;
mod drop_parity_tests;
mod duel_tests;
mod effect_level_tests;
mod effect_scope_tests;
mod effect_zone_tests;
mod elemental_spirit_tests;
mod ensoul_tests;
mod essence_area_tests;
mod essence_boss_tests;
mod essence_custom_tests;
mod essence_others_tests;
mod essence_skill_tests;
mod falling_tests;
mod fear_tests;
mod feature_gate_tests;
mod flood_tests;
mod fort_capture_tests;
mod fort_updater_tests;
mod friendly_npc_tests;
mod geo_editor_tests;
mod geo_vertical_tests;
mod geometric_scope_tests;
mod global_aggro_tests;
mod gm_restriction_tests;
mod grand_boss_tests;
mod ground_channeling_tests;
mod ground_persistence_tests;
mod guard_aggro_tests;
mod henna_tests;
mod hero_voice_tests;
mod hunt_pass_tests;
mod hwid_tests;
mod instance_reenter_tests;
mod instance_script_tests;
mod instance_tests;
mod instance_zone_config_tests;
mod item_auction_tests;
mod item_condition_tests;
mod item_link_tests;
mod item_mana_tests;
mod items_tests;
mod kelbim_fortress_tests;
mod lang_tests;
mod limit_shop_tests;
mod live_gap_tests;
mod lobby_tests;
mod long_time_event_tests;
mod mable_game_tests;
mod magic_lamp_tests;
mod magic_resist_tests;
mod mail_tests;
mod mana_drain_tests;
mod mana_restore_tests;
mod manager_event_tests;
mod manor_tests;
mod melee_variants_tests;
mod mentoring_tests;
mod mercenary_tests;
mod minion_tests;
mod misc_tests;
mod mob_leash_tests;
mod moderation_ip_tests;
mod modifier_parity_tests;
mod monitor_clients_tests;
mod monster_race_tests;
mod move_type_tests;
mod movement_tests;
mod multisell_tests;
mod no_pvp_zone_tests;
mod noble_tests;
mod npc_arrival_tests;
mod npc_cast_tests;
mod npc_click_tests;
mod npc_config_tests;
mod npc_path_tests;
mod npc_regen_tests;
mod npc_tests;
mod object_click_tests;
mod observation_tests;
mod offline_play_tests;
mod offline_trade_tests;
mod olympiad_match_making_tests;
mod olympiad_tests;
mod onhit_tests;
mod orc_fortress_tests;
mod others_scripts_tests;
mod overhit_tests;
mod packet_gap_tests;
mod pagan_temple_tests;
mod party_room_tests;
mod pc_cafe_tests;
mod periodic_tests;
mod petition_tests;
mod pk_penalty_tests;
mod player_actions_tests;
mod player_click_tests;
mod premium_rates_tests;
mod prime_shop_tests;
mod prison_tests;
mod punishment_tests;
mod pvp_kill_tests;
mod quest_config_tests;
mod quests_tests;
mod raid_curse_tests;
mod raid_drop_announce_tests;
mod random_craft_tests;
mod ranged_tests;
mod ranking_power_tests;
mod ranking_tests;
mod rebirth_tests;
mod reduce_current_hp_tests;
mod reflect_tests;
mod relic_tests;
mod resist_tests;
mod resurrect_by_payment_tests;
mod resurrection_tests;
mod revenge_tests;
mod reward_effect_tests;
mod sayune_tests;
mod scheme_buffer_tests;
mod script_hook_tests;
mod secondary_auth_tests;
mod sell_buffs_tests;
mod servitor_tests;
mod shared_zone_tests;
mod shop_stock_tests;
mod shortcuts_tests;
mod shuttles_tests;
mod siege_config_tests;
mod siege_registration_tests;
mod siege_schedule_tests;
mod skill_check_tests;
mod skill_condition_narrow_tests;
mod skill_condition_tests;
mod skill_enchant_tests;
mod skill_rate_tests;
mod skill_shield_tests;
mod skills_tests;
mod snoop_tests;
mod social_tests;
mod sp_extract_tests;
mod special_camera_tests;
mod squash_event_tests;
mod stat_effect_tests;
mod stealth_tests;
mod store_review_tests;
mod subclass_tests;
mod subjugation_tests;
mod surveillance_tests;
mod symbol_tests;
mod target_reconsider_tests;
mod teleport_cmds_tests;
mod teleport_list_tests;
mod timed_hunting_tests;
mod timeline_tests;
mod training_camp_tests;
mod training_zone_tests;
mod trait_damage_tests;
mod transcendent_tests;
mod trigger_skill_tests;
mod tvt_tests;
mod two_handed_tests;
mod unique_gacha_tests;
mod user_command_tests;
mod user_view_info_tests;
mod vip_tests;
mod visibility_tests;
mod vitality_tests;
mod voiced_command_tests;
mod walker_tests;
mod water_tests;
mod weight_tests;
mod world_chat_tests;
mod world_exchange_tests;
mod wyvern_tests;
mod zone_kinds_tests;
mod zones_tests;

/// The dist catalogues — see [`crate::data::dist`]. Re-exported here because
/// nearly every user is a `game_loop::tests` module and `dist::skills()` reads
/// better in them than the full path.
pub(super) use crate::data::dist;

fn test_world() -> (
    World,
    db::CmdTx,
    db::CmdRx,
    UnboundedReceiver<LoginLinkCommand>,
) {
    let (link_tx, link_rx) = tokio::sync::mpsc::unbounded_channel();
    let (db_tx, db_rx) = tokio::sync::mpsc::unbounded_channel();
    let mut world = World::new(link_tx, 7, 3, 0, GameData::for_test(), db_tx.clone());
    apply_dist_general_config(&mut world);
    // See `FloodProtectorsConfig::disabled`: fixtures drive a whole interaction
    // from a single game tick, which the shipped 1 s `Transaction` window would
    // refuse. `flood_tests` turns the protector back on to exercise it.
    world.cfg.flood_protector = crate::config::FloodProtectorsConfig::disabled();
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
/// It is a function because there are three `World::new` sites in these
/// fixtures and only one used to set any of this. `MultipleItemDrop` is the key
/// that proved the point: wiring it broke two tests through the one path that
/// had the block, and a third through a path that did not.
fn apply_dist_general_config(world: &mut World) {
    // `GeneralConfig` derives `Default`, so every bool starts false; these two
    // are `True` on the dist *and* default true in Java, so a test world that
    // left them off would silently exercise the disabled path (G30).
    world.cfg.general.allow_mail = true;
    world.cfg.general.multisell_amount_limit = 10_000;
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
    world.cfg.general.trade_chat = crate::config::general::ChatScope::Region;
    world.cfg.general.global_chat = crate::config::general::ChatScope::Region;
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
        sub_pledge_skills: Default::default(),
        mercenaries: Default::default(),
        exp: 0,
        rank: 0,
        vars: Default::default(),
        id,
        name: format!("Clan{id}"),
        leader_id,
        level: 5,
        reputation_score: 0,
        castle_id: 0,
        members: Vec::new(),
        skills: Default::default(),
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
        crest_id: 0,
        crest_large_id: 0,
        ally_crest_id: 0,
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
fn skill_learn(
    skill_id: i32,
    skill_level: i32,
    name: &str,
    get_level: i32,
    level_up_sp: i64,
) -> crate::data::skill_tree::SkillLearn {
    crate::data::skill_tree::SkillLearn {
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
) -> crate::db::ItemRow {
    crate::db::ItemRow {
        elementals: Default::default(),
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
        augment_option3: 0,
        ensoul_options: [0; 2],
        ensoul_special_option: 0,
        transmog_id: 0,
        blessed: false,
        visual_id: 0,
        visual_stone_id: 0,
    }
}

/// [`item_row_at`] worn in a paperdoll slot named by its raw index, for the
/// fixtures that spell the slot as a number rather than a [`PaperdollSlot`].
fn paperdoll_row(object_id: i32, item_id: i32, slot: i32) -> crate::db::ItemRow {
    item_row_at(object_id, item_id, 1, "PAPERDOLL", slot)
}

/// An `Inventory` written back out as `items` rows — what a `CharData` carries,
/// so a test can build a bag through the real add/equip logic and then load a
/// character from it. Worn items land in "PAPERDOLL" at their slot, the rest in
/// "INVENTORY".
fn inventory_rows(inv: &Inventory) -> Vec<crate::db::ItemRow> {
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
) -> crate::db::ItemRow {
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
        name: None,
        form: crate::data::spawn_data::ZoneForm::Cuboid {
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
            sub_pledge_skills: Default::default(),
            mercenaries: Default::default(),
            exp: 0,
            rank: 0,
            vars: Default::default(),
            id: clan_id,
            name: "Owners".into(),
            leader_id: 100,
            level: 5,
            reputation_score: 0,
            castle_id,
            members: Vec::new(),
            skills: Default::default(),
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
            crest_id: 0,
            crest_large_id: 0,
            ally_crest_id: 0,
            blood_alliance_count: 0,
        },
    );
    let p = world.objects.get_component_mut::<Player>(&100).unwrap();
    p.clan_id = clan_id;
}
/// The lines a refused cast condition sends of its own, in order — empty for
/// a pass or a silent refusal.
fn refusal_sms(r: &Result<(), crate::game_loop::skills::conditions::Refusal>) -> Vec<i16> {
    use crate::game_loop::skills::conditions::RefusalLine;
    fn flat(line: &RefusalLine, out: &mut Vec<i16>) {
        match line {
            RefusalLine::Sm(id) | RefusalLine::SmSkillName(id) => out.push(*id),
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
    world.data.multisells = MultisellData::load_from(
        dist_loc,
        &world.data.item_data,
        &world.data.enchant,
        true,
        true,
    );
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
        lost_exp_on_death: 0,
        exp: 0,
        sp: 0,
        reputation: 0,
        pk_kills: 0,
        raidboss_points: 0,
        pvp_kills: 0,
        total_kills: 0,
        total_deaths: 0,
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
        title: String::new(),
        title_color: crate::model::DEFAULT_TITLE_COLOR,
        faction: 0,
        language: None,
        transmogs: vec![],
        prime_points: 0,
        account_vars: vec![],
        collections: vec![],
        collection_favorites: vec![],
        relics: vec![],
        relic_collections: vec![],
        aden_lab: vec![],
        random_craft: None,
        achievement_box: None,
        hunt_pass: None,
        prisoner: None,
        item_restore: Vec::new(),
        access_level: 0,
        noble: false,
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
        pets: vec![],
        summons: vec![],
        daily_missions: vec![],
        purge: vec![],
        challenge_points: vec![],
        challenge_recharges: vec![],
        henna_potens: vec![],
        spirits: vec![],
        shortcuts: vec![],
        macros: vec![],
        friends: vec![],
        contacts: vec![],
        surveillances: vec![],
        premium_items: vec![],
        quests: Default::default(),
        skill_reuses: vec![],
        item_reuses: vec![],
        skill_buffs: vec![],
    }
}

fn human_fighter_template() -> crate::data::player_template::PlayerTemplate {
    let mut hp_table = vec![0.0; 90];
    let mut mp_table = vec![0.0; 90];
    hp_table[1] = 80.0;
    mp_table[1] = 30.0;
    crate::data::player_template::PlayerTemplate {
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
        // formula reads it bare-handed (`weaponCritical` fallback).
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
    let test_db = migrated_db("create").await;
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
        db::EventTx(db_event_tx),
    );

    let (link_tx, _link_rx) = tokio::sync::mpsc::unbounded_channel();
    let data = GameData {
        root: String::new(),
        experience: crate::data::ExperienceData::empty(),
        player_templates: crate::data::PlayerTemplateData::from_vec(vec![human_fighter_template()]),
        skill_trees: crate::data::SkillTreeData::empty(),
        sell_buff_data: crate::data::sell_buff_data::SellBuffData::default(),
        character_styles: Default::default(),
        fake_player_chat: Default::default(),
        pledge_skill_trees: crate::data::PledgeSkillTreeData::empty(),
        stat_bonus: crate::data::StatBonus::empty(),
        action_data: crate::data::ActionData::empty(),
        item_data: crate::data::ItemData::empty(),
        initial_equipment: crate::data::InitialEquipmentData::empty(),
        initial_shortcuts: crate::data::InitialShortcutData::empty(),
        skill_data: crate::data::SkillData::empty(),
        npc_data: crate::data::NpcData::empty(),
        cubic_data: crate::data::CubicData::empty(),
        fishing_data: crate::data::FishingData::empty(),
        agathions: Default::default(),
        pet_data: Default::default(),
        pet_types: Default::default(),
        pet_acquire_list: Default::default(),
        pet_extract: Default::default(),
        pet_skills: Default::default(),
        raid_drop_announce: Default::default(),
        dynamic_exp_rates: Default::default(),
        enchant_item_options: Default::default(),
        mission_level: Default::default(),
        hunt_pass: Default::default(),
        vip: Default::default(),
        magic_lamp: Default::default(),
        lucky_game: Default::default(),
        attendance_rewards: Default::default(),
        mable_game: Default::default(),
        daily_missions: Default::default(),
        timed_hunting_zones: Default::default(),
        class_list: Default::default(),
        limit_shop: Default::default(),
        prime_shop: Default::default(),
        appearance: Default::default(),
        beauty_shop: Default::default(),
        combination_items: Default::default(),
        equipment_upgrade: Default::default(),
        equipment_upgrade_normal: Default::default(),
        secondary_auth: Default::default(),
        npc_ai_skills: Default::default(),
        spawn_data: crate::data::SpawnData::empty(),
        hit_condition_bonus: crate::data::HitConditionBonusData::default(),
        karma: crate::data::KarmaLossData::empty(),
        enchant_hp_bonus: crate::data::EnchantHpBonusData::empty(),
        ensoul: crate::data::EnsoulData::empty(),
        experience_loss: crate::data::ExperienceLossData::empty(),
        map_region: crate::data::MapRegionData::empty(),
        zone_data: crate::data::ZoneData::empty(),
        door_data: crate::data::DoorData::empty(),
        static_object_data: crate::data::StaticObjectData::empty(),
        buy_lists: crate::data::BuyListData::empty(),
        multisells: MultisellData::empty(),
        instance_templates: crate::data::instance_data::InstanceData::empty(),
        item_auctions: crate::data::item_auction_data::ItemAuctionData::empty(),
        scheme_buffer: crate::data::SchemeBufferData::default(),
        hennas: crate::data::HennaData::empty(),
        manor: crate::data::manor_data::ManorData::empty(),
        recipes: crate::data::RecipeData::empty(),
        routes: Default::default(),
        sayune: Default::default(),
        categories: crate::data::CategoryData::empty(),
        class_change: crate::data::class_change_data::ClassChangeData::default(),
        clan_levels: crate::data::clan_level_data::ClanLevelData::load_from(crate::data::DIST_GAME),
        clan_rewards: Default::default(),
        teleport_list: crate::data::teleport_list_data::TeleportListData::load_from(
            crate::data::DIST_GAME,
        ),
        raid_teleport_list: crate::data::teleport_list_data::TeleportListData::load_raid_from(
            crate::data::DIST_GAME,
        ),
        new_quests: Default::default(),
        collections: Default::default(),
        relics: Default::default(),
        relic_coupons: Default::default(),
        aden_lab: Default::default(),
        random_craft: Default::default(),
        subjugation: Default::default(),
        enchant_challenge: Default::default(),
        henna_potential: Default::default(),
        henna_combination: Default::default(),
        elemental_spirits: Default::default(),
        cursed_weapons: crate::data::CursedWeaponData::empty(),
        siege_towers: std::collections::HashMap::new(),
        siege_schedule: std::collections::HashMap::new(),
        castle_restart_points: std::collections::HashMap::new(),
        clan_halls: std::collections::HashMap::new(),
        castle_siege_guards: crate::data::castle_siege_guards::CastleSiegeGuards::empty(),
        residence_functions: crate::data::residence_function_data::ResidenceFunctionData::default(),
        teleporters: crate::data::TeleporterData::empty(),
        transforms: crate::data::TransformData::empty(),
        armor_sets: crate::data::armor_set_data::ArmorSetData::empty(),
        enchant: crate::data::EnchantData::empty(),
        enchant_skill_groups: crate::data::EnchantSkillGroups::empty(),
        skill_enchant: crate::data::skill_enchant_data::SkillEnchantData::empty(),
        variations: crate::data::VariationData::empty(),
        options: crate::data::OptionData::empty(),
        admin: crate::data::AdminData::empty(),
        combat_caps: crate::data::CombatCaps::default(),
        gm: crate::data::GmSettings::default(),
        skill_check: crate::data::SkillCheckSettings::default(),
        default_access_level: 0,
    };
    let mut world = World::new(link_tx, 7, 3, 0, data, db_tx);
    apply_dist_general_config(&mut world);
    // As in `test_world`: a fixture's bypasses all land in one tick.
    world.cfg.flood_protector = crate::config::FloodProtectorsConfig::disabled();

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
            crate::events::GameEvent::Db(
                e @ (DbEvent::CharacterCreated { .. } | DbEvent::CharactersLoaded { .. }),
            ) => return e,
            _ => continue,
        }
    };
    // The DB thread must report a successful insert, then the reloaded list.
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
    match next_event() {
        DbEvent::CharactersLoaded { chars, .. } => {
            assert_eq!(chars.len(), 1);
            assert_eq!(chars[0].name, name);
            assert_eq!(chars[0].class_id, 0);
            assert_eq!(chars[0].x, -71338);
        }
        _ => panic!("expected CharactersLoaded"),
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
    use crate::model::skill::Skill;
    use crate::model::skill::effects::{SkillEffect, StatModifierEffect};
    use crate::model::stats::{Stat, StatModifierType};

    let (link_tx, link_rx) = tokio::sync::mpsc::unbounded_channel();
    let (db_tx, db_rx) = tokio::sync::mpsc::unbounded_channel();

    let mut hp_table = vec![0.0; 90];
    let mut mp_table = vec![0.0; 90];
    let mut cp_table = vec![0.0; 90];
    hp_table[5] = 100.0;
    mp_table[5] = 50.0;
    cp_table[5] = 100.0;
    let template = crate::data::player_template::PlayerTemplate {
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
        // The dist-universal 4 — the blow formula's bare-hand `weaponCritical`.
        base_crit_rate: 4,
        ..Default::default()
    };
    let mut data = GameData::for_test();
    data.player_templates = crate::data::PlayerTemplateData::from_vec(vec![template]);

    let base = Skill {
        self_continuous: false,
        synergy: false,
        not_broadcastable: false,
        aura: false,
        hiding_messages: false,
        delete_abnormal_on_leave: false,
        necessary_toggle: false,
        fly: None,
        basic_property: model::skill::BasicProperty::None,
        conditions: Vec::new(),
        target_conditions: Vec::new(),
        passive_conditions: Vec::new(),
        without_action: false,
        is_suicide_attack: false,
        icon: String::from("icon.skill0000"),
        trait_type: model::skill::traits::TraitType::None,
        static_reuse: false,
        item_consume_id: 0,
        item_consume_count: 0,
        id: 0,
        level: 1,
        name: String::new(),
        operate_type: OperateType::Active,
        is_continuous: false,
        target_type: TargetType::Other,
        magic_type: 1,
        magic_level: 0,
        magic_critical_rate: 0.0,
        effect_point: 0,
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
        over_hit: false,
        light_soul_max_consume: 0,
        shadow_soul_max_consume: 0,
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
        start_effects: Vec::new(),
        end_effects: Vec::new(),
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
        irreplaceable_buff: false,
        subordination_abnormal_type: "NONE".to_owned(),
        abnormal_instant: false,
        can_cast_while_disabled: false,
        removed_on_damage: false,
        block_action_use_skill: false,
        self_effects: Vec::new(),
        pve_effects: Vec::new(),
        pvp_effects: Vec::new(),
        effects: vec![],
    };
    data.skill_data.insert_for_test(Skill {
        id: 1177,
        name: "Wind Strike".into(),
        target_type: TargetType::EnemyOnly,
        effect_point: -92,
        reuse_delay: 10_000,
        effects: vec![SkillEffect::MagicalDamage {
            power: 12.0,
            debuff_modifier: 1.0,
            races: Vec::new(),
            race_modifier: 1.0,
            abnormals: Vec::new(),
            abnormal_modifier: 1.0,
            repeat_count: 1,
            chance_to_repeat: 0,
        }],
        ..base.clone()
    });
    data.skill_data.insert_for_test(Skill {
        id: 1015,
        name: "Battle Heal".into(),
        target_type: TargetType::Target,
        effect_point: 100,
        hit_time: 1000,
        effects: vec![SkillEffect::Heal { power: 83.0 }],
        ..base.clone()
    });
    data.skill_data.insert_for_test(Skill {
        id: 1068,
        name: "Might".into(),
        target_type: TargetType::Target,
        effect_point: 100,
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
            gate: None,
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
            repeat_count: 1,
            chance_to_repeat: 0,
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
        effect_point: -331,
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
                gate: None,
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
            gate: None,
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

    let mut world = World::new(link_tx, 7, 3, 0, data, db_tx.clone());
    apply_dist_general_config(&mut world);
    // As in `test_world`: a fixture's bypasses all land in one tick.
    world.cfg.flood_protector = crate::config::FloodProtectorsConfig::disabled();
    (world, db_rx, link_rx)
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
    spawn.spawn_into(world);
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
        toggle: false,
        aura: false,
        abnormal_visuals: Vec::new(),
        blocked_abnormals: Vec::new(),
        effects: Vec::new(),
        effector: 0,
        in_use: true,
        subordination_abnormal_type: "NONE".to_owned(),
        abnormal_instant: false,
        irreplaceable: false,
    }
}

/// Stamp a [`test_buff`] carrying `flags` straight onto an existing `Buffs`
/// component — the state a flag gate reads, without going through a real cast.
/// Pass `0` for a buff that is only there to be counted or snapshotted.
///
/// The creature must already carry `Buffs`; a target that does not (a pet, a
/// freshly spawned mob) needs `add_components` with a built list instead.
fn give_flag_buff(world: &mut World, oid: i32, skill_id: i32, flags: u32) {
    world
        .objects
        .get_component_mut::<Buffs>(&oid)
        .expect("target has a Buffs component")
        .0
        .push(model::skill::active_buff::ActiveBuff {
            skill_id,
            effect_flags: flags,
            item_potion: false,
            toggle: false,
            aura: false,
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
        gate: None,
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
/// [`crate::data::npc_data::default_template`]'s, level 85 included.
fn register_npc_kind(world: &mut World, npc_id: i32, type_name: &str) {
    let mut t = crate::data::npc_data::default_template(npc_id);
    t.type_name = type_name.into();
    world.data.npc_data.insert_for_test(t);
}

/// [`register_npc_kind`] at an explicit level.
fn register_npc(world: &mut World, npc_id: i32, type_name: &str, level: i32) {
    let mut t = crate::data::npc_data::default_template(npc_id);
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
    let mut t = crate::data::npc_data::default_template(npc_id);
    t.type_name = type_name.into();
    t.level = level;
    t.base_hp_max = hp;
    t.base_mp_max = mp;
    world.data.npc_data.insert_for_test(t);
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
    world
        .npc_regions
        .entry(extra.1.0)
        .or_default()
        .push(object_id);
    world.objects.spawn(object_id, (npc, extra));
    world.npcs_by_id.entry(npc_id).or_default().push(object_id);
    // Memoized combat stats, from the template registered above (the
    // test-side mirror of `spawn_one`'s `npc_combat_stats` bundle entry).
    let cs = game_loop::npc::npc_combat_stats(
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

/// `RequestBypassToServer` as the client sends it. A client only holds a
/// button after a window showed it: clicking an `npc_<objectId>_…` NPC records
/// it as the last folk NPC (`NpcClick`), and the window records the button in
/// the html action cache. The tests skip the click and the window, so this
/// does both for them before routing: the NPC of an `npc_` command, else the
/// last folk NPC, is the window's origin (none once that NPC is gone). Tests
/// of the validation itself call the handler directly.
fn handle_request_bypass_to_server(world: &mut World, client_id: u32, body: &[u8]) {
    let command = crate::network::client_packets::social::read_bypass_command(body);
    if let Some(npc) = command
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
    if let Some(command) = command
        && let Some(player) = world.player_oid(client_id)
    {
        let origin = world
            .objects
            .get_component::<model::components::player::LastFolkNpc>(&player)
            .map(|n| n.0)
            .filter(|npc| world.objects.has_component::<model::npc::Npc>(npc))
            .unwrap_or(0);
        use super::client::html_actions::HtmlActionScope;
        super::client::html_actions::with_actions(world, client_id, |a| {
            a.clear(HtmlActionScope::Premium);
            a.set_origin(HtmlActionScope::Premium, origin);
            a.add(HtmlActionScope::Premium, command);
        });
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
    use crate::geo::synthetic_region;
    // `world.geo` is shared with the path worker via `Arc` — in tests nothing
    // has cloned it yet, so it can be mutated in place.
    Arc::get_mut(&mut world.geo)
        .expect("geo Arc not shared yet")
        .set_region(20, 18, synthetic_region(crate::geo::wall_column));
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

/// The `RankingHistory.store` every character store ends with.
fn expect_ranking_history(db_rx: &mut db::CmdRx, oid: i32) {
    match db_rx.try_recv() {
        Ok(db::DbCommand::StoreRankingHistory { char_id, .. }) => assert_eq!(char_id, oid),
        _ => panic!("expected the ranking history after the store"),
    }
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

/// Whether `pkt` is an `ExCharInfo`, Essence's only way to show a player.
fn is_char_info(pkt: &[u8]) -> bool {
    is_ex(pkt, server_packets::opcodes::EX_CHAR_INFO)
}

/// The object id carried by an `ExCharInfo` (ex opcode + the cached block's
/// length, then the object id).
fn char_info_object_id(pkt: &[u8]) -> i32 {
    assert!(is_char_info(pkt), "not an ExCharInfo");
    i32::from_le_bytes(pkt[5..9].try_into().unwrap())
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
        .insert_for_test(crate::data::item_data::template::ItemTemplate {
            item_id: 57,
            name: "Adena".into(),
            kind: crate::data::item_data::kinds::ItemKind::Etc,
            body_part: 0,
            is_stackable: true,
            type1: 4,
            type2: 5,
            is_quest_item: false,
            ..crate::data::item_data::template::ItemTemplate::for_test()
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
    world.data.experience = crate::data::ExperienceData::from_table(
        {
            let mut table = vec![0, 0, 1000, 2000, 3000, 4000, 5000, 50000, 100_000];
            for level in 9..=81i64 {
                table.push(100_000 + (level - 8) * 100_000);
            }
            table
        },
        81,
    );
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
        world.data.player_templates = crate::data::PlayerTemplateData::from_vec(vec![t]);
    }
    // Adena template so auto-loot stacks it.
    insert_adena_template(&mut world);
    let mut t = crate::data::npc_data::default_template(40001);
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
    t.drop_list_death.push(crate::data::npc_data::DropHolder {
        item_id: 57,
        min: 5,
        max: 5,
        chance: 70.0,
    });
    world.data.npc_data.insert_for_test(t);
    // Loot needs a runtime id block (normally pushed by the DB thread at boot).
    world.id_pool = 0x2000_0000..0x2000_1000;
    // AutoLoot=True is the dist configuration this slice targets.
    world.cfg.character.auto_loot = true;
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
/// Drop two players into one party directly — the invite/accept packet dance
/// is exercised in `social_tests`; here only the resulting state matters.
fn put_in_party(world: &mut World, leader: i32, member: i32) {
    use crate::model::components::social::PartyRef;
    use crate::model::party::{LootRule, Party};

    let party_id = world.next_party_id;
    world.next_party_id += 1;
    let mut party = Party::new(leader, LootRule::FindersKeepers, 0);
    party.members.push(member);
    world.parties.insert(party_id, party);
    world.objects.add_components(&leader, PartyRef(party_id));
    world.objects.add_components(&member, PartyRef(party_id));
}

fn spawn_targeted_monster(
    world: &mut World,
    a_rx: &mut UnboundedReceiver<bytes::Bytes>,
    npc_oid: i32,
    x: i32,
) {
    let (npc, extra) = model::npc::Npc::for_test(npc_oid, 40001, x, 0, 0, 5000, 30);
    world
        .npc_regions
        .entry(extra.1.0)
        .or_default()
        .push(npc_oid);
    world.objects.spawn(npc_oid, (npc, extra));
    let cs = game_loop::npc::npc_combat_stats(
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
    w.write_u8(0); // active: no auto-use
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
    w.write_u8(0); // share location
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
    // Java writes the mask only for a player (or fake player) sender.
    let tail = (ty == crate::enums::ChatType::Whisper.client_id() && oid != 0)
        .then(|| r.read_u8().map(|mask| (mask, r.read_u8().unwrap_or(0))))
        .flatten();
    // The Essence sender tail: one 0 byte for a non-player, else rank,
    // castle, `d 0` share slot, mentee and background, after a 0 byte on
    // clan and alliance chat.
    let rest = r.remaining();
    assert!(
        rest == 1 || rest == 11 || rest == 12,
        "unexpected CreatureSay tail of {rest} bytes"
    );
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
            2 | 3 => {
                r.read_i32()?;
            }
            5 | 10 | 13 => {
                r.read_i16()?;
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
    world.data.map_region =
        crate::data::MapRegionData::from_regions(vec![crate::data::map_region::MapRegion {
            name: "test_town".into(),
            loc_id,
            bbs: 0,
            respawn_points: vec![respawn],
            tiles: vec![(20, 18)], // the tile containing (0,0)
            ..Default::default()
        }]);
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
    // As the invites would have counted it: the party, every member but the
    // leader.
    world.party_count += 1;
    world.party_member_count += members.len() as i32 - 1;
    id
}

/// Put `oid` in olympiad mode (`isInOlympiadMode`), as the port into a
/// stadium leaves a fighter, on game 0 — the fixture the olympiad-mode gates
/// are tested against.
fn enter_olympiad_mode(world: &mut World, oid: i32) {
    world.objects.add_components(
        &oid,
        model::components::player::OlympiadFighter {
            game_id: 0,
            in_mode: true,
            start: true,
            side: 1,
            last_loc: None,
        },
    );
}

/// Undo [`enter_olympiad_mode`].
fn leave_olympiad_mode(world: &mut World, oid: i32) {
    world
        .objects
        .remove_component::<model::components::player::OlympiadFighter>(&oid);
}

/// Put `oid` and `opponent` in the same olympiad game.
fn start_olympiad_match(world: &mut World, oid: i32, opponent: i32) {
    enter_olympiad_mode(world, oid);
    enter_olympiad_mode(world, opponent);
}

fn acquire_skill_body(skill_id: i32, skill_level: i32, acquire_type: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(skill_id);
    w.write_i16(skill_level as i16);
    w.write_i16(0); // sub-level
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
    world.data.root = crate::data::DIST_GAME.to_string();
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
        world.data.player_templates = crate::data::PlayerTemplateData::from_vec(all);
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
            .insert_for_test(crate::data::item_data::template::ItemTemplate {
                item_id,
                name: name.into(),
                kind: crate::data::item_data::kinds::ItemKind::Etc,
                body_part: 0,
                is_stackable,
                type1: 4,
                type2: if is_quest_item { 3 } else { 5 },
                is_quest_item,
                ..crate::data::item_data::template::ItemTemplate::for_test()
            });
    }
    for npc_id in [20120i32, 20517] {
        let mut t = crate::data::npc_data::default_template(npc_id);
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
    use crate::model::skill::effects::{SkillEffect, StatModifierEffect};
    use crate::model::stats::{Stat, StatModifierType};
    Skill {
        self_continuous: false,
        synergy: false,
        not_broadcastable: false,
        aura: false,
        hiding_messages: false,
        delete_abnormal_on_leave: false,
        necessary_toggle: false,
        fly: None,
        basic_property: model::skill::BasicProperty::None,
        conditions: Vec::new(),
        target_conditions: Vec::new(),
        passive_conditions: Vec::new(),
        without_action: false,
        is_suicide_attack: false,
        icon: String::from("icon.skill0000"),
        trait_type: model::skill::traits::TraitType::None,
        static_reuse: false,
        item_consume_id: 0,
        item_consume_count: 0,
        id,
        level: 1,
        name: format!("Clan Skill {id}"),
        operate_type: OperateType::Passive,
        is_continuous: false,
        target_type: TargetType::Self_,
        magic_type: 2,
        magic_level: 0,
        magic_critical_rate: 0.0,
        effect_point: 0,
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
        over_hit: false,
        light_soul_max_consume: 0,
        shadow_soul_max_consume: 0,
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
        start_effects: Vec::new(),
        end_effects: Vec::new(),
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
        irreplaceable_buff: false,
        subordination_abnormal_type: "NONE".to_owned(),
        abnormal_instant: false,
        can_cast_while_disabled: false,
        removed_on_damage: false,
        block_action_use_skill: false,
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
            gate: None,
        })],
    }
}

/// A stand-in for `CommonSkill.CLAN_ADVENT` (skill 19009 lv.1). The real skill
/// lives in the dist `stats/skills` set, which the synthetic test `SkillData`
/// doesn't load — register this so the clan login/logout path has something to
/// apply. Permanent (`abnormal_time = -1`), one +5% PAtk stat modifier standing
/// in for the full six-effect aura.
fn clan_advent_test_skill() -> Skill {
    use crate::model::skill::effects::{SkillEffect, StatModifierEffect};
    use crate::model::stats::{Stat, StatModifierType};
    Skill {
        self_continuous: false,
        synergy: false,
        not_broadcastable: false,
        aura: false,
        hiding_messages: false,
        delete_abnormal_on_leave: false,
        necessary_toggle: false,
        fly: None,
        basic_property: model::skill::BasicProperty::None,
        conditions: Vec::new(),
        target_conditions: Vec::new(),
        passive_conditions: Vec::new(),
        without_action: false,
        is_suicide_attack: false,
        icon: String::from("icon.skill0000"),
        trait_type: model::skill::traits::TraitType::None,
        static_reuse: false,
        item_consume_id: 0,
        item_consume_count: 0,
        id: 19009,
        level: 1,
        name: "Clan Advent".into(),
        operate_type: OperateType::Other,
        is_continuous: false,
        target_type: TargetType::Self_,
        magic_type: 2,
        magic_level: 0,
        magic_critical_rate: 0.0,
        effect_point: 100,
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
        over_hit: false,
        light_soul_max_consume: 0,
        shadow_soul_max_consume: 0,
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
        start_effects: Vec::new(),
        end_effects: Vec::new(),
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
        irreplaceable_buff: false,
        subordination_abnormal_type: "NONE".to_owned(),
        abnormal_instant: false,
        can_cast_while_disabled: false,
        removed_on_damage: false,
        block_action_use_skill: false,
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
            gate: None,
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
    kind: crate::data::zone_data::ZoneKind,
    x1: i32,
    x2: i32,
    y1: i32,
    y2: i32,
) {
    world.data.zone_data.insert(crate::data::zone_data::Zone {
        id: 0,
        name: format!("test_{kind:?}"),
        kind,
        territory: Territory {
            name: None,
            form: crate::data::spawn_data::ZoneForm::Cuboid { x1, x2, y1, y2 },
            min_z: -1000,
            max_z: 1000,
        },
        castle_id: 0,
        fort_id: 0,
        clan_hall_id: 0,
        effect: None,
        damage: None,
        swamp: None,
        condition: None,
        mother_tree: None,
        sayune_map_id: -1,
        gate: crate::data::zone_data::ZoneGate::default(),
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
/// [`crate::data::DIST_GAME`], run through the same strip `HtmCache.loadFile`
/// applies, with `%objectId%` resolved to `object_id`. Comparing against the
/// raw file would fail on the comments and whitespace the cache removes, and
/// asserting "non-empty" would happily accept the *wrong* page.
fn dist_page(relative: &str, object_id: i32) -> String {
    let path = format!("{}{relative}", crate::data::DIST_GAME);
    let raw = std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("dist page {path}"));
    crate::data::htm_cache::strip_htm(&raw).replace("%objectId%", &object_id.to_string())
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

/// A `clan_members` roster row: level 1, no title, main pledge, power grade 5
/// (Java's "new member"). A test that cares about rank or level overrides it —
/// `ClanMember { level: 40, ..clan_member(id, "Lordy") }`.
fn clan_member(char_id: i32, name: &str) -> model::clan::ClanMember {
    model::clan::ClanMember {
        online_time_ms: 0,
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
        temp_treasury: 0,
    }
}

/// A siege with one registered attacker clan (9999), so `start_siege`
/// runs rather than cancelling for want of attackers.
fn siege_with_attacker(castle_id: i32) -> model::siege::Siege {
    let mut siege = model::siege::Siege::new(castle_id);
    siege.add_clan(9999, model::siege::SiegeClanType::Attacker);
    siege
}

/// A synthetic siege-zone cuboid tied to `castle_id`.
fn insert_siege_zone(world: &mut World, castle_id: i32, x1: i32, x2: i32, y1: i32, y2: i32) {
    world.data.zone_data.insert(crate::data::zone_data::Zone {
        id: 0,
        name: format!("test_siege_{castle_id}"),
        kind: crate::data::zone_data::ZoneKind::Siege,
        territory: Territory {
            name: None,
            form: crate::data::spawn_data::ZoneForm::Cuboid { x1, x2, y1, y2 },
            min_z: -1000,
            max_z: 1000,
        },
        castle_id,
        fort_id: 0,
        clan_hall_id: 0,
        effect: None,
        damage: None,
        swamp: None,
        condition: None,
        mother_tree: None,
        sayune_map_id: -1,
        gate: crate::data::zone_data::ZoneGate::default(),
        teleport: None,
    });
}

/// The `HqZone` patch an attacker must stand in to plant a base camp
/// (`castle_hq.xml`). Siege fixtures that build a headquarters need one.
fn insert_hq_zone(world: &mut World, castle_id: i32, x1: i32, x2: i32, y1: i32, y2: i32) {
    world.data.zone_data.insert(crate::data::zone_data::Zone {
        id: 0,
        name: format!("test_hq_{castle_id}"),
        kind: crate::data::zone_data::ZoneKind::Hq,
        territory: Territory {
            name: None,
            form: crate::data::spawn_data::ZoneForm::Cuboid { x1, x2, y1, y2 },
            min_z: -1000,
            max_z: 1000,
        },
        castle_id,
        fort_id: 0,
        clan_hall_id: 0,
        effect: None,
        damage: None,
        swamp: None,
        condition: None,
        mother_tree: None,
        sayune_map_id: -1,
        gate: crate::data::zone_data::ZoneGate::default(),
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
    method: crate::data::door_data::DoorOpenMethod,
) -> crate::data::door_data::DoorTemplate {
    crate::data::door_data::DoorTemplate {
        id: door_id,
        name: "test_door".into(),
        // A thin wall crossing the x axis at x≈100, like the geo unit tests.
        node_x: [98, 102, 102, 98],
        node_y: [-50, -50, 50, 50],
        node_z: -100,
        height: 200,
        x: 100,
        y: 0,
        z: -100,
        hp_max: 1000,
        p_def: 100,
        m_def: 100,
        // Java's `targetable` default.
        targetable: true,
        show_hp: false,
        open_by_default: false,
        open_method: method,
        open_time: 3,
        close_time: 2,
        random_time: 0,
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
        .insert_for_test(crate::data::item_data::template::ItemTemplate {
            item_id: 1061,
            name: "Greater Healing Potion".into(),
            kind: crate::data::item_data::kinds::ItemKind::Etc,
            body_part: 0,
            is_stackable: true,
            type1: 4,
            type2: 5,
            is_quest_item: false,
            ..crate::data::item_data::template::ItemTemplate::for_test()
        });
    world
        .data
        .buy_lists
        .insert_for_test(crate::data::buy_list_data::BuyList {
            list_id: 3,
            npcs: vec![30001],
            products: vec![
                crate::data::buy_list_data::Product::unlimited(41, 100, 0),
                crate::data::buy_list_data::Product::unlimited(1061, 10, 0),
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
            .insert_for_test(crate::data::item_data::template::ItemTemplate {
                item_id,
                name: name.into(),
                kind: crate::data::item_data::kinds::ItemKind::Etc,
                body_part: 0,
                is_stackable: true,
                type1: 4,
                type2: if is_quest_item { 3 } else { 5 },
                is_quest_item,
                ..crate::data::item_data::template::ItemTemplate::for_test()
            });
    }
}

/// A collection quest for the engine tests, shaped like Salvation's Q623 The
/// Finest Food. Talking to [`Self::NPC`] creates the state and the `start`
/// event starts it. Each [`Self::MOB`] kill then pays one [`Self::ITEM`]
/// through `giveItemRandomly`. Essence's own quests arrive in E9 and E12.
struct CollectionTestQuest;

impl CollectionTestQuest {
    const ID: i32 = 900;
    const NAME: &'static str = "CollectionTest";
    const NPC: i32 = 31521;
    const MOB: i32 = 21315;
    const ITEM: i32 = 7200;

    /// Registers the quest and its item in `world`, alone.
    fn install(world: &mut World) {
        world.quests = Arc::new(crate::game_loop::quests::QuestRegistry::new(vec![
            Arc::new(CollectionTestQuest),
        ]));
        add_quest_items(world, &[(Self::ITEM, "Buffalo Meat", true)]);
    }

    /// Talks `cid` into the quest through the NPC at `npc_oid`.
    fn start(world: &mut World, cid: u32, npc_oid: i32) {
        handle_request_bypass_to_server(
            world,
            cid,
            &bypass_body(&format!("npc_{npc_oid}_Script {}", Self::NAME)),
        );
        handle_request_bypass_to_server(
            world,
            cid,
            &bypass_body(&format!("npc_{npc_oid}_Script {} start", Self::NAME)),
        );
    }
}

impl crate::game_loop::quests::QuestScript for CollectionTestQuest {
    fn id(&self) -> i32 {
        Self::ID
    }
    fn name(&self) -> &'static str {
        Self::NAME
    }
    fn html_dir(&self) -> &'static str {
        ""
    }
    fn start_npcs(&self) -> &[i32] {
        &[Self::NPC]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[Self::NPC]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[Self::MOB]
    }
    fn quest_items(&self) -> &[i32] {
        &[Self::ITEM]
    }
    fn on_talk(&self, ctx: &mut crate::game_loop::quests::QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        None
    }
    fn on_event(
        &self,
        ctx: &mut crate::game_loop::quests::QuestCtx,
        event: &str,
    ) -> Option<String> {
        if event == "start" && ctx.has_qs() && ctx.is_created() {
            ctx.start_quest();
        }
        None
    }
    fn on_kill(&self, ctx: &mut crate::game_loop::quests::QuestCtx) {
        if ctx.has_qs() && ctx.is_cond(1) {
            ctx.give_item_randomly(Self::ITEM, 1, 100, 1.0, true);
        }
    }
}

/// Register a stackable shot item with a specific `ItemHandler` (e.g. a fishing
/// shot) and a `default_action`.
fn add_shot_item(
    world: &mut World,
    item_id: i32,
    name: &str,
    handler: crate::data::item_data::kinds::ItemHandler,
    default_action: crate::data::item_data::kinds::ActionType,
) {
    world
        .data
        .item_data
        .insert_for_test(crate::data::item_data::template::ItemTemplate {
            default_action,
            item_id,
            name: name.into(),
            kind: crate::data::item_data::kinds::ItemKind::Etc,
            body_part: 0,
            is_stackable: true,
            type1: 4,
            type2: 5,
            is_quest_item: false,
            handler,
            ..crate::data::item_data::template::ItemTemplate::for_test()
        });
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
    grade: crate::data::item_data::kinds::CrystalType,
    handler: crate::data::item_data::kinds::ItemHandler,
    skill_id: i32,
) -> crate::data::item_data::template::ItemTemplate {
    use crate::data::item_data::kinds::{ActionType, ItemHandler};
    crate::data::item_data::template::ItemTemplate {
        item_id,
        name: format!("shot{item_id}"),
        kind: crate::data::item_data::kinds::ItemKind::Etc,
        crystal_type: grade,
        body_part: crate::data::item_data::SLOT_NONE,
        is_stackable: true,
        is_quest_item: false,
        handler,
        // The real shots' `default_action`, which `rechargeShots` filters on.
        default_action: match handler {
            ItemHandler::SoulShots | ItemHandler::BlessedSoulShots => ActionType::Soulshot,
            ItemHandler::SpiritShot | ItemHandler::BlessedSpiritShot => ActionType::Spiritshot,
            ItemHandler::BeastSoulShot => ActionType::SummonSoulshot,
            ItemHandler::BeastSpiritShot => ActionType::SummonSpiritshot,
            ItemHandler::FishShots => ActionType::Fishingshot,
            _ => ActionType::default(),
        },
        item_skills: vec![(skill_id, 1)],
        typed_skills: Vec::new(),
        equip_reuse_delay_ms: 0,
        reuse_delay: 0,
        shared_reuse_group: 0,
        ..crate::data::item_data::template::ItemTemplate::for_test()
    }
}

/// A graded weapon template that consumes `ss`/`sps` shots per charge.
fn shot_weapon(
    world: &mut World,
    item_id: i32,
    grade: crate::data::item_data::kinds::CrystalType,
    ss: i32,
    sps: i32,
) {
    world
        .data
        .item_data
        .insert_for_test(crate::data::item_data::template::ItemTemplate {
            item_id,
            name: format!("weapon{item_id}"),
            kind: crate::data::item_data::kinds::ItemKind::Weapon,
            crystal_type: grade,
            body_part: crate::data::item_data::SLOT_R_HAND,
            is_stackable: false,
            is_quest_item: false,
            ..crate::data::item_data::template::ItemTemplate::for_test()
        });
    world
        .data
        .item_data
        .set_weapon_shots_for_test(item_id, ss, sps);
}

/// The reassembled html of a `sendCBHtml` batch: each `ShowBoard` carries
/// `"<chunk id>\u{8}<part>"` after the eight nav strings, and the client
/// concatenates the parts in 101/102/103 order (`"null"` = unused chunk).
fn board_html(pkts: &[Vec<u8>]) -> String {
    pkts.iter()
        .filter(|p| p[0] == server_packets::opcodes::SHOW_BOARD)
        .filter_map(|p| {
            let mut r = commons::network::PacketReader::new(&p[2..]);
            for _ in 0..8 {
                r.read_string().unwrap();
            }
            let content = r.read_string().unwrap_or_default();
            let part = content
                .split_once('\u{8}')
                .map(|(_, part)| part.to_string());
            part.filter(|part| part != "null")
        })
        .collect()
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
    world.data.admin = crate::data::AdminData::load_from(crate::data::DIST_GAME);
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

/// The text of an `S1_TEXT` SystemMessage (id 1983) — how `sendMessage` reaches
/// the client, and the only way to read a GM command's own feedback in a test.
fn system_message_text(pkt: &[u8]) -> Option<String> {
    if pkt[0] != server_packets::opcodes::SYSTEM_MESSAGE
        || pkt.len() < 5
        || i16::from_le_bytes([pkt[1], pkt[2]]) != server_packets::sm_ids::S1_TEXT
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

/// The effect count in an `ExUserInfoAbnormalVisualEffect` packet (0xFE:0x15B),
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
/// sits before the shadow and light soul bytes; bit 0x01 = message-refusal /
/// silence.
fn etc_status_mask(pkts: &[Vec<u8>]) -> Option<u8> {
    pkts.iter().find(|p| p[0] == 0xF9).map(|p| p[p.len() - 3])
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
        crate::data::teleporter_data::TeleportHolder {
            name: "NORMAL".into(),
            teleport_type: crate::data::teleporter_data::TeleportType::Normal,
            locations: vec![crate::data::teleporter_data::TeleportLocation {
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

/// A fresh database built by the migrations — the same schema production gets
/// from `l2r-migrate up`: SQLite, or PostgreSQL under `L2R_TEST_DATABASE_URL`.
/// The test removes it when it is done.
///
/// Not a copy of the untracked runtime `interlude_classic.db`: that made the
/// test skip on a fresh clone or CI, and fail whenever someone's local copy was
/// stale or empty, with an error that pointed nowhere near the cause.
pub(crate) async fn migrated_db(tag: &str) -> commons::db::testing::TestDb {
    use migration::MigratorTrait;
    let test_db = commons::db::testing::TestDb::new(tag).await;
    let db = commons::db::connect(&test_db.url, 1).await.unwrap();
    migration::Migrator::up(&db, None).await.unwrap();
    db.close().await.unwrap();
    test_db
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
        loc: Some(crate::data::spawn_data::FixedLoc {
            x: 100,
            y: 100,
            z: 0,
            heading: 0,
        }),
        respawn_secs: 60,
        respawn_random_secs: 0,
        respawn_pattern: None,
        chase_range: 0,
        db_save: false,
        locations: Vec::new(),
        minions: Vec::new(),
    };
    SpawnTemplate {
        file: "test/day-night.xml".to_string(),
        name: Some("test-day-night".to_string()),
        ai: Some("DayNightSpawns".to_string()),
        spawn_by_default: true,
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

/// The grassy arena's six fighter spawns and its spectator spawn.
const ARENA_SPAWNS: [(i32, i32, i32); 6] = [
    (-89597, -252841, -3320),
    (-89578, -252826, -3320),
    (-89558, -252858, -3320),
    (-86544, -252846, -3320),
    (-86565, -252863, -3320),
    (-86580, -252824, -3320),
];
const SPECTATOR_SPAWN: (i32, i32, i32) = (-88077, -252849, -3020);

/// One stadium zone (311, the grassy arena) and its instance template 147,
/// without doors or buffers.
fn add_stadium_zone(world: &mut World) {
    use crate::data::instance_data::{EnterType, ExitType, InstanceTemplate};
    world
        .data
        .instance_templates
        .insert_for_test(InstanceTemplate {
            id: 147,
            name: None,
            max_worlds: -1,
            duration_min: -1,
            empty_destroy_min: -1,
            eject_min: None,
            remove_buff: Default::default(),
            enter_type: EnterType::Fixed,
            enter_locations: Vec::new(),
            conditions: Vec::new(),
            reenter: Default::default(),
            rates: Default::default(),
            allow_player_summon: false,
            is_pvp: false,
            exit: ExitType::Origin,
            doors: Vec::new(),
            groups: Vec::new(),
        });
    world
        .data
        .zone_data
        .insert_olympiad_stadium(crate::data::zone_data::OlympiadStadiumZone {
            zone_id: 311,
            instance_template_id: 147,
            spawns: ARENA_SPAWNS.to_vec(),
            spectator_spawns: vec![SPECTATOR_SPAWN],
        });
}
