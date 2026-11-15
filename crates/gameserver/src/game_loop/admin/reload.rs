//! `AdminReload` — `//reload <type> [value]`, `//reload_menu` and
//! `//reload_menu_page <n>`.
//!
//! Each type re-reads its datapack the way boot does (same options, same
//! dependencies on already-loaded items and skills), tells every GM
//! "<name>: Reloaded …." and ends with Java's WARNING line. An unknown type
//! is the usage line and no warning.
//!
//! Kept from Java: `item` also re-reads the enchant HP bonus table, `skill`
//! also the skill trees, `npc` rebuilds the AI skill buckets (Java fills them
//! while parsing the templates), `relic` and `reliccollection` both re-read
//! `RelicData` (the port parses the collections with it), and `quest` with no
//! value reloads every compiled script. The menu's `npc $value` button sends
//! a value the `npc` case ignores.
//!
//! The types with no data in this port — `characterstyles`,
//! `crystalizable`, `dynamicexprate`, `elementalattribute`,
//! `petskill`, `raiddropannounce` — and the master handlers
//! (`effect`, `handler`, compiled in) only answer. `enchant` re-reads the
//! enchant item data and groups; the item options aren't loaded here.
//!
//! The live-world types: `fence` removes every fence and spawns the
//! datapack's again; `crest`, `cw` and `instance` re-read their tables
//! through the DB thread, the same loads boot runs. `door`, `staticobject`,
//! `clanhall` and `zone` re-read their data only (deviation): Java spawns a
//! second set of doors and static objects next to the old ones, replaces the
//! clan hall objects, and rebuilds and re-enters every zone, none of which
//! the port's id-keyed world survives. `spawn` replaces the templates where
//! Java appends a second copy, and `castle` and `walker` are data-only in
//! Java too.

use crate::data;
use crate::game_loop::helpers::{self, send_message, send_sys_message};
use crate::world::World;

const RELOAD_USAGE: &str = "Usage: //reload <type> [parameters]";

/// Java `ITEMS_PER_PAGE`: 2 columns × 8 rows.
const ITEMS_PER_PAGE: usize = 16;

/// Java `RELOAD_COMMANDS`, the menu's buttons in its order.
const RELOAD_COMMANDS: &[(&str, &str)] = &[
    ("Access", "admin_reload access"),
    ("Action", "admin_reload action"),
    ("Aden Lab", "admin_reload adenlab"),
    ("Agathion", "admin_reload agathion"),
    ("Appearance", "admin_reload appearance"),
    ("Armor Sets", "admin_reload sets"),
    ("Attendance", "admin_reload attendance"),
    ("Beauty Shop", "admin_reload beautyshop"),
    ("BuyList", "admin_reload buylist"),
    ("Castle", "admin_reload castle"),
    ("Category", "admin_reload category"),
    ("Char Styles", "admin_reload characterstyles"),
    ("Clan Hall", "admin_reload clanhall"),
    ("Clan Level", "admin_reload clanlevel"),
    ("Clan Reward", "admin_reload clanreward"),
    ("Class List", "admin_reload classlist"),
    ("Collection", "admin_reload collection"),
    ("Combination", "admin_reload combination"),
    ("Config", "admin_reload config"),
    ("Crests", "admin_reload crest"),
    ("Crystalizable", "admin_reload crystalizable"),
    ("Cubic", "admin_reload cubic"),
    ("Cursed Weapons", "admin_reload cw"),
    ("Daily Mission", "admin_reload dailymission"),
    ("Doors", "admin_reload door"),
    ("Dynamic Exp Rate", "admin_reload dynamicexprate"),
    ("Effects", "admin_reload effect"),
    ("Elem. Attribute", "admin_reload elementalattribute"),
    ("Elem. Spirit", "admin_reload elementalspirit"),
    ("Ench Challenge Pts", "admin_reload enchantchallengepoint"),
    ("Ench Item HP Bonus", "admin_reload enchantitemhpbonus"),
    ("Ench Skill Groups", "admin_reload enchantskillgroups"),
    ("Enchant", "admin_reload enchant"),
    ("Ensoul", "admin_reload ensoul"),
    ("Equipment Upgrade", "admin_reload equipmentupgrade"),
    ("Experience", "admin_reload experience"),
    ("Experience Loss", "admin_reload experienceloss"),
    ("Fake Player Chat", "admin_reload fakeplayerchat"),
    ("Fence", "admin_reload fence"),
    ("Fishing", "admin_reload fishing"),
    ("Handler", "admin_reload handler"),
    ("Henna", "admin_reload henna"),
    ("Henna Pat. Pot.", "admin_reload hennapatternpotential"),
    ("Hit Condition Bonus", "admin_reload hitconditionbonus"),
    ("HTM (path/x.htm)", "admin_reload htm $value"),
    ("HTML (path/x.htm)", "admin_reload html $value"),
    ("Hunt Pass", "admin_reload huntpass"),
    ("Initial Equipment", "admin_reload initialequipment"),
    ("Initial Shortcut", "admin_reload initialshortcut"),
    ("Instance", "admin_reload instance"),
    ("Item", "admin_reload item"),
    ("Karma Loss", "admin_reload karmaloss"),
    ("L2Store", "admin_reload primeshop"),
    ("Limit Shop", "admin_reload limitshop"),
    ("Localisations", "admin_reload localisations"),
    ("Lucky Game", "admin_reload luckygame"),
    ("Mable Game", "admin_reload mablegame"),
    ("Magic Lamp", "admin_reload magiclamp"),
    ("Map Region", "admin_reload mapregion"),
    ("Mission Level", "admin_reload missionlevel"),
    ("Multisell", "admin_reload multisell"),
    ("New Quest", "admin_reload newquest"),
    ("NPC", "admin_reload npc $value"),
    ("Options", "admin_reload options"),
    ("Pet Acquire", "admin_reload petacquire"),
    ("Pet Data", "admin_reload petdata"),
    ("Pet Extract", "admin_reload petextract"),
    ("Pet Skill", "admin_reload petskill"),
    ("Pet Type", "admin_reload pettype"),
    ("Player Template", "admin_reload playertemplate"),
    ("Quest", "admin_reload quest $value"),
    ("Raid Drop Announce", "admin_reload raiddropannounce"),
    ("Raid Teleport List", "admin_reload raidteleportlist"),
    ("Random Craft", "admin_reload randomcraft"),
    ("Recipe", "admin_reload recipe"),
    ("Relic", "admin_reload relic"),
    ("Relic Collection", "admin_reload reliccollection"),
    ("Relic Coupon", "admin_reload reliccoupon"),
    ("Residence Funcs", "admin_reload residencefunctions"),
    ("Sayune", "admin_reload sayune"),
    ("Secondary Auth", "admin_reload secondaryauth"),
    ("Shuttle", "admin_reload shuttle"),
    ("Siege Schedule", "admin_reload siegeschedule"),
    ("Skill", "admin_reload skill"),
    ("Skill Enchant", "admin_reload skillenchant"),
    ("Skill Tree", "admin_reload skilltree"),
    ("Spawn", "admin_reload spawn"),
    ("Static Objects", "admin_reload staticobject"),
    ("Subjugation", "admin_reload subjugation"),
    ("Subjugation Gacha", "admin_reload subjugationgacha"),
    ("Teleport", "admin_reload teleport"),
    ("Teleport List", "admin_reload teleportlist"),
    ("Timed Hunting Zone", "admin_reload timedhuntingzone"),
    ("Transform", "admin_reload transform"),
    ("Variation", "admin_reload variation"),
    ("VIP", "admin_reload vip"),
    ("Walker", "admin_reload walker"),
    ("Zone", "admin_reload zone"),
];

/// Java `AdminData.broadcastMessageToGMs`: `sendMessage` to every GM.
pub(crate) fn broadcast_message_to_gms(world: &World, text: &str) {
    for (client_id, oid) in world.in_game_clients() {
        if helpers::is_gm(world, oid) {
            send_message(world, client_id, text);
        }
    }
}

pub(super) fn admin_reload(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let mut st = full.split(' ').filter(|t| !t.is_empty());
    let actual = st.next().unwrap_or_default();
    if actual.eq_ignore_ascii_case("admin_reload_menu") {
        show_reload_menu(world, client_id, full, 0);
        return;
    }
    if actual.eq_ignore_ascii_case("admin_reload_menu_page") {
        let page = match st.next() {
            None => 0,
            Some(t) => match t.parse::<i32>() {
                Ok(p) => p,
                Err(_) => return super::handler_nfe(world, client_id, full, t),
            },
        };
        show_reload_menu(world, client_id, full, page);
        return;
    }
    if !actual.eq_ignore_ascii_case("admin_reload") {
        return;
    }
    let Some(kind) = st.next() else {
        show_reload_menu(world, client_id, full, 0);
        return;
    };
    let gm = helpers::player_name_or_empty(world, object_id);
    let root = world.data.root.clone();
    let cfg = &world.cfg;
    let max_player_level = cfg.character.maximum_player_level;
    let reloaded = match kind.to_lowercase().as_str() {
        "access" => {
            world.data.admin = data::AdminData::load_from(&root);
            "Access"
        }
        "action" => {
            world.data.action_data = data::ActionData::load_from(&root);
            "Action data"
        }
        // `AdenLaboratoryData.reload()` is `load()`, which never reads
        // `AdenLabEnabled` — only the boot call is gated on it.
        "adenlab" => {
            world.data.aden_lab = data::aden_lab_data::AdenLabData::load_from(&root, true);
            "Aden Laboratory data"
        }
        "agathion" => {
            world.data.agathions = data::agathion_data::AgathionData::load_from(
                &root,
                &world.data.item_data,
                &world.data.skill_data,
            );
            "Agathion data"
        }
        "appearance" => {
            world.data.appearance =
                data::appearance_data::AppearanceData::load_from(&root, &world.data.item_data);
            "appearance item data"
        }
        "attendance" => {
            world.data.attendance_rewards =
                data::attendance_reward_data::AttendanceRewardData::load_from(
                    &root,
                    cfg.attendance.enabled,
                    &world.data.item_data,
                );
            "Attendance Reward data"
        }
        "beautyshop" => {
            world.data.beauty_shop = data::beauty_shop_data::BeautyShopData::load_from(&root);
            "Beauty Shop data"
        }
        "buylist" => {
            world.data.buy_lists = data::BuyListData::load_from(
                &root,
                &world.data.item_data,
                cfg.general.custom_buylist_load,
                cfg.general.correct_prices,
            );
            "Buylists"
        }
        "castle" => {
            world.data.castle_siege_guards =
                data::castle_siege_guards::CastleSiegeGuards::load_from(&root);
            "Castle data"
        }
        "category" => {
            world.data.categories = data::CategoryData::load_from(&root);
            "Category data"
        }
        "characterstyles" => "Character Styles data",
        "clanhall" => {
            world.data.clan_halls = data::clan_hall_data::load_clan_halls(&root);
            "Clan Hall data"
        }
        "clanlevel" => {
            world.data.clan_levels = data::clan_level_data::ClanLevelData::load_from(&root);
            "Clan Level data"
        }
        "clanreward" => {
            world.data.clan_rewards = data::clan_reward_data::ClanRewardData::load_from(&root);
            "Clan Reward data"
        }
        "classlist" => {
            world.data.class_list = data::class_list_data::ClassListData::load_from(&root);
            "Class List data"
        }
        "collection" => {
            world.data.collections =
                data::collection_data::CollectionData::load_from(&root, &world.data.item_data);
            "Collection data"
        }
        "combination" => {
            world.data.combination_items =
                data::combination_items_data::CombinationItemsData::load_from(
                    &root,
                    &world.data.item_data,
                );
            "Combination data"
        }
        "config" => {
            world.cfg = crate::config::Config::load_from(&root).combat();
            "Configs"
        }
        "crest" => {
            let _ = world.db.send(crate::db::DbCommand::ReloadCrests);
            "Crests"
        }
        "crystalizable" => "item crystalization data",
        "cubic" => {
            world.data.cubic_data = data::CubicData::load_from(&root);
            "Cubic data"
        }
        "cw" => {
            // `load()` re-parses the xml, then `restore()` overlays the
            // table's rows: the answering `CursedWeaponsLoaded` rebuilds the
            // weapons from the fresh config, as at boot.
            world.data.cursed_weapons = data::CursedWeaponData::load_from(&root);
            let _ = world.db.send(crate::db::DbCommand::ReloadCursedWeapons);
            "Cursed Weapons"
        }
        "dailymission" => {
            world.data.daily_missions = data::daily_mission_data::DailyMissionData::load_from(
                &root,
                world.data.mission_level.current_season(),
            );
            "Daily Mission data"
        }
        "door" => {
            world.data.door_data = data::DoorData::load_from(&root);
            "Doors"
        }
        "dynamicexprate" => "Dynamic Exp Rate data",
        "effect" => "effect master handler",
        "elementalattribute" => "Elemental Attribute data",
        "elementalspirit" => {
            world.data.elemental_spirits =
                data::elemental_spirit_data::ElementalSpiritData::load_from(&root);
            "Elemental Spirit data"
        }
        "enchant" => {
            world.data.enchant = data::EnchantData::load_from(&root);
            "item enchanting data"
        }
        "enchantchallengepoint" => {
            world.data.enchant_challenge =
                data::enchant_challenge_data::EnchantChallengeData::load_from(
                    &root,
                    &world.data.item_data,
                );
            "Enchant Challenge Point data"
        }
        "enchantitemhpbonus" => {
            world.data.enchant_hp_bonus = data::EnchantHpBonusData::load_from(&root);
            "Enchant Item HPBonus data"
        }
        "enchantskillgroups" => {
            world.data.enchant_skill_groups = data::EnchantSkillGroups::load_from(&root);
            "Enchant Skill Groups data"
        }
        "ensoul" => {
            world.data.ensoul = data::EnsoulData::load_from(&root);
            "Ensoul data"
        }
        "equipmentupgrade" => {
            world.data.equipment_upgrade =
                data::equipment_upgrade_data::EquipmentUpgradeData::load_from(
                    &root,
                    &world.data.item_data,
                );
            // `EquipmentUpgradeNormalData.reload` fails every open window
            // first.
            world.broadcast_to_all_online(
                &crate::network::server_packets::ex_upgrade_system_normal_result_fail(),
            );
            world.data.equipment_upgrade_normal =
                data::equipment_upgrade_normal_data::EquipmentUpgradeNormalData::load_from(&root);
            "Equipment Upgrade data"
        }
        "experience" => {
            world.data.experience = data::ExperienceData::load_from_with(&root, max_player_level);
            "Experience data"
        }
        "experienceloss" => {
            world.data.experience_loss =
                data::ExperienceLossData::load_from_with(&root, max_player_level);
            "Experience Loss data"
        }
        "fakeplayerchat" => {
            world.data.fake_player_chat = data::fake_player_data::FakePlayerChatData::load_from(
                &root,
                cfg.fake_players.enabled && cfg.fake_players.chat,
            );
            "Fake Player Chat data"
        }
        "fence" => {
            // `FenceData.load`: every fence it holds (the datapack's and the
            // `//addfence` ones, which it spawns too) is removed, then the
            // datapack's are spawned again.
            for id in world.fences.iter().copied().collect::<Vec<_>>() {
                crate::game_loop::space::fences::delete_me(world, id);
            }
            crate::game_loop::space::fences::spawn_at_boot(world);
            "Fence data"
        }
        "fishing" => {
            world.data.fishing_data = data::FishingData::load_from(&root);
            "Fishing data"
        }
        "handler" => "master handler",
        "henna" => {
            world.data.hennas = data::HennaData::load_from(&root);
            "Henna data"
        }
        "hennapatternpotential" => {
            world.data.henna_potential = data::henna_potential_data::HennaPotentialData::load_from(
                &root,
                &world.data.item_data,
            );
            "Henna Pattern Potential data"
        }
        "hitconditionbonus" => {
            world.data.hit_condition_bonus = data::HitConditionBonusData::load_from(&root);
            "Hit Condition Bonus data"
        }
        "htm" | "html" => {
            reload_html(world, client_id, &gm, &root, st.next());
            send_sys_message(world, client_id, WARNING);
            return;
        }
        "huntpass" => {
            world.data.hunt_pass = data::hunt_pass_data::HuntPassData::load_from(
                &root,
                cfg.hunt_pass.enabled,
                &world.data.item_data,
            );
            "Hunt Pass data"
        }
        "initialequipment" => {
            world.data.initial_equipment = data::InitialEquipmentData::load_from(&root);
            "Initial Equipment data"
        }
        "initialshortcut" => {
            world.data.initial_shortcuts = data::InitialShortcutData::load_from(&root);
            "Initial Shortcut data"
        }
        "instance" => {
            // Names and templates, then `restoreInstanceTimes` from the table.
            world.data.instance_templates = data::instance_data::InstanceData::load_from(&root);
            let _ = world.db.send(crate::db::DbCommand::ReloadInstanceTimes);
            "Instances data"
        }
        "item" => {
            world.data.item_data =
                data::ItemData::load_from_with(&root, cfg.general.custom_items_load);
            if cfg.custom_depositable_items.enabled {
                world
                    .data
                    .item_data
                    .apply_custom_depositable(cfg.custom_depositable_items.quest_items);
            }
            world.data.enchant_hp_bonus = data::EnchantHpBonusData::load_from(&root);
            "Items"
        }
        "karmaloss" => {
            world.data.karma = data::KarmaLossData::load_from_with(&root, max_player_level);
            "Karma Loss data"
        }
        "limitshop" => {
            world.data.limit_shop =
                data::limit_shop_data::LimitShopData::load_from(&root, &world.data.item_data);
            "Limit Shop data"
        }
        // `SystemMessageId`/`NpcStringId.loadLocalisations` and the two
        // `*LocalisationData.load`, which read nothing with `MultiLangEnable`
        // off. In-game clients take the new tables at once.
        "localisations" => {
            let tables =
                std::sync::Arc::new(world.localisations.reload(&root, &world.cfg.multilingual));
            crate::game_loop::social::lang::install_tables(world, tables);
            "Localisation data"
        }
        "luckygame" => {
            world.data.lucky_game = data::lucky_game_data::LuckyGameData::load_from(&root);
            "Lucky Game data"
        }
        "mablegame" => {
            world.data.mable_game = data::mable_game_data::MableGameData::load_from(&root);
            "Mable Game data"
        }
        "magiclamp" => {
            world.data.magic_lamp = data::magic_lamp_data::MagicLampData::load_from(&root);
            "Magic Lamp data"
        }
        "mapregion" => {
            world.data.map_region = data::MapRegionData::load_from(&root);
            "Map Region data"
        }
        "missionlevel" => {
            world.data.mission_level = data::mission_level::MissionLevelData::load_from(&root);
            "Mission Level data"
        }
        "multisell" => {
            world.data.multisells = data::MultisellData::load_from(
                &root,
                &world.data.item_data,
                &world.data.enchant,
                cfg.general.custom_multisell_load,
                cfg.general.correct_prices,
            );
            "Multisells"
        }
        "newquest" => {
            world.data.new_quests = data::new_quest_data::NewQuestData::load_from(
                &root,
                i32::from(world.data.experience.max_level),
            );
            "New Quest data"
        }
        "npc" => {
            let mut npc_data = data::NpcData::load_from_with(
                &root,
                cfg.general.custom_npc_data,
                cfg.fake_players.enabled,
            );
            if !cfg.random_craft.drop_materials {
                npc_data.remove_random_craft_materials();
            }
            npc_data.apply_stat_multipliers(&cfg.npc_stat_multipliers);
            world.data.npc_ai_skills =
                data::NpcAiSkillIndex::build(&npc_data, &world.data.skill_data);
            world.data.npc_data = npc_data;
            "Npcs"
        }
        "options" => {
            world.data.options = data::OptionData::load_from(&root);
            "Options data"
        }
        "petacquire" => {
            world.data.pet_acquire_list = data::pet_acquire_list::PetAcquireList::load_from(&root);
            "Pet Acquire data"
        }
        "petdata" => {
            world.data.pet_data = data::pet_data::PetData::load_from(&root);
            "Pet Data data"
        }
        "petextract" => {
            world.data.pet_extract = data::pet_extract_data::PetExtractData::load_from(&root);
            "Pet Extract data"
        }
        "petskill" => "Pet Skill data",
        "pettype" => {
            world.data.pet_types = data::pet_type_data::PetTypeData::load_from(&root);
            "Pet Type data"
        }
        "playertemplate" => {
            world.data.player_templates =
                data::PlayerTemplateData::load_from_with(&root, world.data.experience.max_level);
            "Player Template data"
        }
        "primeshop" => {
            world.data.prime_shop =
                data::prime_shop_data::PrimeShopData::load_from(&root, &world.data.item_data);
            "Prime Shop data"
        }
        "quest" => {
            match st.next() {
                Some(value) if !value.chars().all(|c| c.is_ascii_digit()) => {
                    if let Some(q) = world.quests.by_name(value) {
                        crate::game_loop::quests::dispatch::reload_script(world, q);
                    }
                    broadcast_message_to_gms(world, &format!("{gm}: Reloaded Quest Name:{value}."));
                }
                Some(value) => {
                    let Ok(quest_id) = value.parse::<i32>() else {
                        return super::handler_nfe(world, client_id, full, value);
                    };
                    if let Some(q) = world.quests.by_id(quest_id).filter(|q| q.id() > 0) {
                        crate::game_loop::quests::dispatch::reload_script(world, q);
                    }
                    broadcast_message_to_gms(
                        world,
                        &format!("{gm}: Reloaded Quest ID:{quest_id}."),
                    );
                }
                None => {
                    crate::game_loop::quests::dispatch::reload_all_scripts(world);
                    send_sys_message(world, client_id, "All scripts have been reloaded.");
                    broadcast_message_to_gms(world, &format!("{gm}: Reloaded Quests."));
                }
            }
            send_sys_message(world, client_id, WARNING);
            return;
        }
        "raiddropannounce" => "Raid Drop Announce data",
        "raidteleportlist" => {
            world.data.raid_teleport_list =
                data::teleport_list_data::TeleportListData::load_raid_from(&root);
            "Raid Teleport List data"
        }
        "randomcraft" => {
            world.data.random_craft =
                data::random_craft_data::RandomCraftData::load_from(&root, &world.data.item_data);
            "Random Craft data"
        }
        "recipe" => {
            world.data.recipes = data::RecipeData::load_from(&root);
            "Recipe data"
        }
        "relic" | "reliccollection" => {
            world.data.relics =
                data::relic_data::RelicData::load_from(&root, cfg.relic_system.enabled);
            if kind.eq_ignore_ascii_case("relic") {
                "Relic data"
            } else {
                "Relic Collection data"
            }
        }
        "reliccoupon" => {
            world.data.relic_coupons = data::relic_coupon_data::RelicCouponData::load_from(
                &root,
                &world.data.item_data,
                &world.data.relics,
            );
            "Relic Coupon data"
        }
        "residencefunctions" => {
            world.data.residence_functions =
                data::residence_function_data::ResidenceFunctionData::load_from(&root);
            "Residence Functions data"
        }
        "sayune" => {
            world.data.sayune = data::sayune_data::SayuneData::load_from(&root);
            "Sayune data"
        }
        "secondaryauth" => {
            world.data.secondary_auth =
                data::secondary_auth_data::SecondaryAuthData::load_from(&root);
            "Secondary Auth data"
        }
        "sets" => {
            world.data.armor_sets = data::armor_set_data::ArmorSetData::load_from(&root);
            "Armor sets data"
        }
        "shuttle" => {
            crate::game_loop::space::shuttles::reload(world);
            "Shuttle data"
        }
        "siegeschedule" => {
            world.data.siege_schedule = data::siege_data::load_siege_schedule(&root);
            "Siege Schedule data"
        }
        "skill" => {
            let mut skills = data::SkillData::load_from_with(&root, cfg.general.custom_skills_load);
            skills.apply_skill_duration_list(&cfg.character.skill_duration_list);
            world.data.skill_data = skills;
            world.data.skill_trees = data::SkillTreeData::load_from(&root);
            "Skills"
        }
        "skillenchant" => {
            let mut skill_enchant = data::skill_enchant_data::SkillEnchantData::load_from(&root);
            for (old_id, new_id) in world.data.skill_data.replace_skill_pairs() {
                skill_enchant.add_replaced(old_id, new_id);
            }
            world.data.skill_enchant = skill_enchant;
            "Skill Enchant data"
        }
        "skilltree" => {
            world.data.skill_trees = data::SkillTreeData::load_from(&root);
            "Skill Tree data"
        }
        "spawn" => {
            world.data.spawn_data = data::SpawnData::load_from(&root);
            "Spawn data"
        }
        "staticobject" => {
            world.data.static_object_data = data::StaticObjectData::load_from(&root);
            "Static Object data"
        }
        "subjugation" | "subjugationgacha" => {
            world.data.subjugation = data::subjugation_data::SubjugationData::load_from(&root);
            if kind.eq_ignore_ascii_case("subjugation") {
                "Subjugation data"
            } else {
                "Subjugation Gacha data"
            }
        }
        "teleport" => {
            world.data.teleporters = data::TeleporterData::load_from(&root);
            "Teleports"
        }
        "teleportlist" => {
            world.data.teleport_list = data::teleport_list_data::TeleportListData::load_from(&root);
            "Teleport List data"
        }
        "timedhuntingzone" => {
            world.data.timed_hunting_zones =
                data::timed_hunting_zone_data::TimedHuntingZoneData::load_from(&root);
            "Timed Hunting Zone data"
        }
        "transform" => {
            world.data.transforms = data::TransformData::load_from(&root);
            "transform data"
        }
        "variation" => {
            world.data.variations = data::VariationData::load_from(&root);
            "Variation data"
        }
        "vip" => {
            world.data.vip = data::vip_data::VipData::load_from(&root, cfg.vip.enabled);
            "Vip data"
        }
        "walker" => {
            world.data.routes = data::RouteData::load_from(&root);
            send_sys_message(world, client_id, "All walkers have been reloaded");
            "Walkers"
        }
        "zone" => {
            world.data.zone_data = data::ZoneData::load_from(&root);
            "Zones"
        }
        _ => {
            send_message(world, client_id, RELOAD_USAGE);
            return;
        }
    };
    broadcast_message_to_gms(world, &format!("{gm}: Reloaded {reloaded}."));
    send_sys_message(world, client_id, WARNING);
}

const WARNING: &str = "WARNING: There are several known issues regarding this feature. Reloading server data during runtime is STRONGLY NOT RECOMMENDED for live servers, just for developing environments.";

/// The `htm`/`html` case. With a path, re-read that file or directory under
/// `data/html/`; without, `HtmCache.reload()`. The megabytes are Java's
/// `(float)` size printed as the `double` it widens to.
fn reload_html(world: &World, client_id: u32, gm: &str, root: &str, path: Option<&str>) {
    use crate::data::htm_cache;
    match path {
        Some(path) => {
            let file = std::path::PathBuf::from(format!("{root}data/html/{path}"));
            if htm_cache::reload_cache_path(&file).is_some() {
                let name = file
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                broadcast_message_to_gms(world, &format!("{gm}: Reloaded Htm File:{name}."));
            } else {
                send_sys_message(world, client_id, "File or Directory does not exist.");
            }
        }
        None => {
            let stats = htm_cache::reload_cache(root);
            send_sys_message(
                world,
                client_id,
                &format!(
                    "Cache[HTML]: {} megabytes on {} files loaded",
                    helpers::java_double(f64::from(stats.megabytes() as f32)),
                    stats.files
                ),
            );
            broadcast_message_to_gms(world, &format!("{gm}: Reloaded Htms."));
        }
    }
}

/// `showReloadMenu`: `reload.htm` with the page's buttons. The page is
/// `getHtm` then `content.replace`, so a missing file is that NPE.
fn show_reload_menu(world: &World, client_id: u32, full: &str, page: i32) {
    let path = format!("{}data/html/admin/reload.htm", world.data.root);
    let Some(content) = crate::data::htm_cache::read_htm_for_client(world, client_id, &path) else {
        return super::handler_exception(
            world,
            client_id,
            full,
            "java.lang.NullPointerException: Cannot invoke \"String.replace(java.lang.CharSequence, java.lang.CharSequence)\" because \"content\" is null",
        );
    };
    let content = content.replace("%buttons%", &reload_buttons(page));
    super::menu::send_admin_html_content(world, client_id, &content);
}

/// `generateReloadButtons`. A page past the end draws no buttons; a negative
/// one is `RELOAD_COMMANDS.get` out of bounds in Java, and the same empty
/// grid here.
fn reload_buttons(page: i32) -> String {
    let total = RELOAD_COMMANDS.len();
    let total_pages = total.div_ceil(ITEMS_PER_PAGE);
    let start = (page.max(0) as usize).saturating_mul(ITEMS_PER_PAGE);
    let end = (start + ITEMS_PER_PAGE).min(total);
    let mut html = String::from(
        "<table width=260 cellspacing=0 cellpadding=0><tr><td fixwidth=50>Value:</td><td fixwidth=150 height=25><edit var=\"value\" width=148></td></tr></table><br><table width=260>",
    );
    let mut i = start;
    while i < end {
        html.push_str("<tr>");
        for (label, action) in &RELOAD_COMMANDS[i..(i + 2).min(end)] {
            html.push_str(&format!(
                "<td><button value=\"{label}\" action=\"bypass {action}\" width=125 height=22 back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\"></td>"
            ));
        }
        if !(end - start).is_multiple_of(2) && i + 2 > end {
            html.push_str("<td></td>");
        }
        html.push_str("</tr>");
        i += 2;
    }
    html.push_str("</table>");
    if total_pages > 1 {
        html.push_str("<table width=260><tr><td width=80 align=center>");
        if page > 0 {
            html.push_str(&format!(
                "<button value=\"◄ Prev\" action=\"bypass -h admin_reload_menu_page {}\" width=75 height=21 back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\">",
                page - 1
            ));
        } else {
            html.push_str("<button value=\"◄ Prev\" action=\"\" width=75 height=21 back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\">");
        }
        html.push_str(&format!(
            "</td><td width=100 align=center><font color=\"LEVEL\">Page {} / {total_pages}</font></td><td width=80 align=center>",
            page + 1
        ));
        if page < total_pages as i32 - 1 {
            html.push_str(&format!(
                "<button value=\"Next ►\" action=\"bypass -h admin_reload_menu_page {}\" width=75 height=21 back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\">",
                page + 1
            ));
        } else {
            html.push_str("<button value=\"Next ►\" action=\"\" width=75 height=21 back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\">");
        }
        html.push_str("</td></tr></table>");
    }
    html
}
