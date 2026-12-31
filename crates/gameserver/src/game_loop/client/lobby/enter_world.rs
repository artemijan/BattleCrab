use crate::game_loop::clans::clan_name_or_empty;
use crate::game_loop::clans::clan_of;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::helpers::send_to_client;
use tracing::info;

use super::INTRO_VIDEO_VAR;
use crate::game_loop::session::{ClientSession, InGame, Session};
use crate::game_loop::world::World;
use data::model::PlayerData;
use data::model::components::combat::{AttackState, TargetRef};
use data::model::components::space::ClientPos;
use network::server_packets;

const USM_ERTHEIA_INTRO_FOR_ERTHEIA: i32 = 147;
const USM_ERTHEIA_INTRO_FOR_OTHERS: i32 = 148;

pub(crate) fn handle_enter_world(world: &mut World, client_id: u32) {
    use network::enter_world as ew;
    use network::user_info::user_info;

    let Some(ClientSession::Entering(s)) = world.clients.remove(&client_id) else {
        if let Some(cs) = world.clients.remove(&client_id) {
            world.clients.insert(client_id, cs);
        }
        return;
    };
    let (session, mut bundle) = s.into_ingame();
    apply_clan_flags(world, &mut bundle);

    let learned = reward_skills_at_load(world, &mut bundle);

    crate::game_loop::stats::weight::apply_at_load(world, &mut bundle);
    crate::game_loop::skills::expertise::apply_at_load(world, &mut bundle);

    crate::game_loop::character::good_evil::enter_world_colors(world, &mut bundle.player);
    let faction_greeting =
        crate::game_loop::character::good_evil::enter_world_greeting(world, &bundle.player);

    let intro_video = world.cfg.character.show_intro_video
        && bundle.variables.0.remove(INTRO_VIDEO_VAR).is_some();
    let name = bundle.player.name.clone();
    let object_id = bundle.player.object_id;
    let class_id_for_log = bundle.player.class_id;
    let pending_buffs = std::mem::take(&mut bundle.pending_buffs);
    let illegal_skills = std::mem::take(&mut bundle.illegal_skills);
    // The session joins `world.clients` only after the burst, so whatever the
    // restore sends before that goes nowhere.
    spawn_into(bundle, world);
    restore_char_data(world, object_id);

    let Some(view) = data::model::PlayerView::of(&world.objects, object_id) else {
        world
            .clients
            .insert(client_id, ClientSession::InGame(session));
        return;
    };
    let mut view = view;
    view.clan_crest_large_id =
        crate::game_loop::character::player_info::clan_crest_large_id(world, view.p.clan_id);
    let player = view.p;
    let objects = &world.objects;
    let variables =
        objects.get_component::<data::model::components::player::PlayerVariables>(&object_id);
    let empty_variables = data::model::components::player::PlayerVariables::default();
    let variables = variables.unwrap_or(&empty_variables);
    let data = &world.data;

    session.send(user_info(
        &view,
        data,
        &world.cfg.character,
        crate::game_loop::character::player_info::calculate_relation(world, view.p),
    ));
    if world.cfg.character.enable_vitality {
        let bonus = if player.vitality_points > 0 {
            world.cfg.rates.rate_vitality_exp_multiplier
        } else {
            1.0
        };
        let items_used = variables.get_int(data::model::components::player::VITALITY_ITEMS_USED, 0);
        session.send(ew::ex_vitality_effect_info(
            player,
            bonus,
            items_used,
            world.cfg.rates.vitality_max_items_allowed,
        ));
    }
    if let Some(macros) =
        objects.get_component::<data::model::components::player::Macros>(&object_id)
    {
        for pkt in server_packets::send_all_macros(macros) {
            session.send(pkt);
        }
    }
    session.send(ew::ex_get_bookmark_info(player));
    for pkt in ew::item_lists(view.inventory, data, &ew::OwnerRows::default()) {
        session.send(pkt);
    }
    if let Some(shortcuts) =
        objects.get_component::<data::model::components::player::Shortcuts>(&object_id)
    {
        session.send(server_packets::shortcut_init(
            shortcuts,
            crate::game_loop::items::appearance::shortcut_item_tail(
                Some(view.inventory),
                data,
                player.race,
            ),
        ));
    }
    session.send(ew::ex_basic_action_list(data));
    let empty_henna = data::model::components::skills::HennaSlots::default();
    session.send(crate::game_loop::character::henna::henna_info_packet(
        world,
        player.class_id,
        objects
            .get_component::<data::model::components::skills::HennaSlots>(&object_id)
            .unwrap_or(&empty_henna),
        variables,
    ));
    if let Some(pkt) = crate::game_loop::helpers::skill_list_packet(world, object_id) {
        session.send(pkt);
    }
    session.send(ew::acquire_skill_list(
        player,
        view.skills,
        objects.get_component::<data::model::components::skills::ReplacedSkills>(&object_id),
        data,
        world.cfg.character.maximum_player_level,
    ));
    let expertise_penalty = objects
        .get_component::<data::model::components::stats::ExpertisePenalty>(&object_id)
        .copied()
        .unwrap_or_default();
    session.send(ew::etc_status_update(
        0,
        0,
        objects
            .get_component::<data::model::components::stats::WeightPenalty>(&object_id)
            .map_or(0, |w| w.level),
        expertise_penalty.weapon,
        expertise_penalty.armor,
        0,
    ));
    if player.clan_id == 0 {
        session.send(server_packets::ex_pledge_waiting_list_alarm());
    }
    session.send(ew::ex_subjob_info(player, ew::SUBJOB_NO_CHANGES));
    session.send(ew::ex_user_info_inven_weight(
        object_id,
        view.inventory,
        data,
        crate::game_loop::stats::weight::max_load(world, object_id),
    ));
    session.send(ew::ex_adena_inven_count(view.inventory));
    session.send(ew::ex_storage_max_count(
        player.race,
        player.is_gm(&world.data),
        &world.cfg.character,
        view.mods,
    ));
    session.send(ew::ex_user_info_equip_slot(
        object_id,
        view.inventory,
        &world.data.appearance,
        player.race,
        None,
    ));
    if let Some(text) = &faction_greeting {
        session.send(server_packets::system_message_with(
            server_packets::sm_ids::S1_2,
            &[server_packets::SmParam::Text(text.clone())],
        ));
        session.send(server_packets::ex_show_screen_message(text, 2, 10000));
    }
    if let Some(quests) =
        objects.get_component::<data::model::components::social::Quests>(&object_id)
    {
        session.send(ew::quest_list(quests, |name| world.quests.quest_id(name)));
    }
    session.send(server_packets::ex_rotation(object_id, view.pos.heading));
    if let Some(friends) =
        objects.get_component::<data::model::components::social::Friends>(&object_id)
    {
        session.send(crate::game_loop::social::friends::l2_friend_list_packet(
            world, friends,
        ));
    }
    if intro_video
        && !world
            .data
            .categories
            .contains("ALLOWED_BALTHUS_CLASSES", player.class_id)
    {
        session.send(server_packets::ex_show_usm(
            if player.race == data::enums::Race::Ertheia.ordinal() {
                USM_ERTHEIA_INTRO_FOR_ERTHEIA
            } else {
                USM_ERTHEIA_INTRO_FOR_OTHERS
            },
        ));
    }
    if let Some(reuses) =
        objects.get_component::<data::model::components::skills::Reuses>(&object_id)
    {
        session.send(server_packets::skill_cool_time(
            reuses,
            world.tick,
            &world.data.skill_data,
        ));
    }
    session.send(server_packets::ex_vote_system_info(
        player.rec_left,
        player.rec_have,
    ));

    send_burst_tail(world, &session, &view, object_id, learned);

    info!(
        "GameLoop: '{name}' entered the world ({} online).",
        world.objects.count::<data::model::Player>()
    );
    world
        .clients
        .insert(client_id, ClientSession::InGame(session));
    report_illegal_skills(world, object_id, &name, class_id_for_log, &illegal_skills);

    run_login_hooks(world, client_id, object_id, &pending_buffs);
}

fn apply_clan_flags(world: &World, bundle: &mut PlayerData) {
    if let Some(clan) = world.clans.get(&bundle.player.clan_id) {
        bundle.player.clan_leader = clan.leader_id == bundle.player.object_id;
        bundle.player.pledge_class = data::model::clan::pledge_class_floor(
            clan.pledge_class_of(bundle.player.object_id),
            bundle.player.is_noble,
            bundle.player.is_hero,
        );
    } else {
        bundle.player.clan_leader = false;
        bundle.player.pledge_class =
            data::model::clan::pledge_class_floor(0, bundle.player.is_noble, bundle.player.is_hero);
    }
}

fn reward_skills_at_load(world: &World, bundle: &mut PlayerData) -> usize {
    let (granted, removed) = crate::game_loop::death::reward_skill_grants(
        &world.data,
        &world.cfg.character,
        bundle.player.class_id,
        bundle.player.race,
        bundle.player.level,
        &bundle.skills.0,
        bundle.player.is_gm(&world.data),
        bundle.player.is_dual_class_active(),
        &|_| false,
    );
    for id in removed {
        bundle.skills.0.remove(&id);
        if !(3080..=3259).contains(&id) {
            bundle.shortcuts.0.retain(|_, sc| {
                !(sc.kind == data::model::shortcut::ShortcutType::Skill && sc.id == id)
            });
        }
    }
    let race_skills = crate::game_loop::death::race_skill_grants(
        &world.data,
        bundle.player.race,
        bundle.player.level,
        &bundle.skills.0,
    );
    let learned = crate::game_loop::death::new_skill_count(&granted, &bundle.skills.0);
    bundle.skills.0.extend(race_skills);
    for &(id, lvl) in &granted {
        bundle.skills.0.insert(id, lvl);
        for sc in bundle.shortcuts.0.values_mut() {
            if sc.kind == data::model::shortcut::ShortcutType::Skill && sc.id == id {
                sc.level = lvl;
            }
        }
    }
    learned
}

fn send_burst_tail(
    world: &World,
    session: &Session<InGame>,
    view: &data::model::PlayerView<'_>,
    object_id: i32,
    learned: usize,
) {
    use network::enter_world as ew;
    use network::user_info::user_info;
    let data = &world.data;
    session.send(user_info(
        view,
        data,
        &world.cfg.character,
        crate::game_loop::character::player_info::calculate_relation(world, view.p),
    ));
    // No `ExSetCompassZoneCode` here: an out-of-range code (such as 0) leaves
    // the client refusing to open the world map. The first `revalidate_zone`
    // sends the real one.
    session.send(ew::move_to_location(object_id, view.pos));
    for kind in 0..4 {
        session.send(server_packets::ex_auto_soul_shot(0, true, kind));
    }
    session.send(ew::abnormal_status_update(
        &data::model::components::skills::Buffs::default(),
        &[],
        world.tick,
    ));
    session.send(ew::system_message(ew::SM_WELCOME));
    if world.cfg.character.auto_learn_skills && learned > 0 {
        session.send(server_packets::system_message_with(
            server_packets::sm_ids::S1_2,
            &[server_packets::SmParam::Text(format!(
                "You have learned {learned} new skills."
            ))],
        ));
    }
}

fn report_illegal_skills(
    world: &mut World,
    object_id: i32,
    name: &str,
    class_id_for_log: i32,
    illegal_skills: &[(i32, i32)],
) {
    for (skill_id, level) in illegal_skills {
        let skill_name = world
            .data
            .skill_data
            .get(*skill_id, *level)
            .map_or_default(|s| s.name.clone());
        crate::game_loop::moderation::punishment::handle_illegal_player_action(
            world,
            object_id,
            &format!(
                "Player {name} has invalid skill {skill_name} ({skill_id}/{level}), \
                 class:{class_id_for_log}"
            ),
            data::model::punishment::IllegalActionPunishment::Broadcast,
        );
    }
}

fn run_login_hooks(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    pending_buffs: &[data::model::rows::SkillBuffRow],
) {
    use crate::game_loop::combat::pvp;
    use crate::game_loop::items::{enchant, item_mana};

    crate::game_loop::space::instances::restore_on_login(world, object_id);
    crate::game_loop::events::ceremony_of_chaos::on_login(world, object_id);
    // The over-enchant sweep runs before the protection window, so a punished
    // login is still punished.
    enchant::over_enchant_sweep(world, object_id);
    crate::game_loop::combat::spawn_protection::arm(world, object_id);
    if crate::game_loop::character::certification::restore(world, object_id) {
        crate::game_loop::admin::refresh_skill_list(world, object_id);
    }
    show_clan_notice_at_login(world, client_id, object_id);
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, object_id);
    // Buffs resume the time they had left at logout. Restored after the passive
    // refresh, so they stack on the same base, and before the spawn broadcast,
    // so others see the buffed state.
    crate::game_loop::skills::effects::restore_persisted_buffs(world, object_id, pending_buffs);
    crate::game_loop::items::item_reuse::send_restored_groups(world, client_id, object_id);
    crate::game_loop::character::beauty_shop::send_item_list(world, object_id);
    // The default GM state is applied before the spawn broadcast, so an
    // invisible GM is never described to nearby players.
    if world
        .objects
        .get_component::<data::model::Player>(&object_id)
        .is_some_and(|p| p.is_gm(&world.data))
    {
        crate::game_loop::admin::apply_gm_startup(world, client_id, object_id);
    }
    crate::game_loop::space::visibility::on_enter_world(world, client_id, object_id);
    crate::game_loop::items::cursed_weapon::on_enter_world(world, client_id, object_id);
    let due = world.tick + world.cfg.character.character_data_store_interval_ticks;
    world.player_autosave_due.insert(object_id, due);
    crate::game_loop::character::reco::start_reco_give_task(world, object_id);
    crate::game_loop::siege::set_side_on_login(world, object_id);
    crate::game_loop::space::zones::revalidate_zone(world, object_id, true);
    crate::game_loop::clans::on_enter_world(world, client_id, object_id);
    crate::game_loop::clans::academy::notify_partner_on_login(world, object_id);
    crate::game_loop::social::friends::on_enter_world(world, object_id);
    crate::game_loop::olympiad::on_enter_world(world, object_id);
    pvp::update_pvp_title_and_color(world, object_id, false);
    crate::game_loop::moderation::punishment::on_enter_world(world, client_id, object_id);
    crate::game_loop::mail::on_enter_world(world, object_id);
    crate::game_loop::character::take_break::start(world, object_id);
    crate::game_loop::social::friends::notify_online(world, object_id);
    let last_access = world
        .objects
        .get_component::<data::model::Player>(&object_id)
        .map_or(0, |p| p.last_access);
    crate::game_loop::space::zones::on_player_login_inside(world, object_id, last_access);
    crate::game_loop::quests::notify_login(world, client_id, object_id);
    crate::game_loop::admin::premium::on_enter_world(world, object_id);
    crate::game_loop::upkeep::announcements::show(world, client_id, object_id);
    crate::game_loop::upkeep::restart::send_login_notice(world, client_id);
    if crate::game_loop::helpers::player_var(world, object_id, "EXPOFF") == Some("true") {
        crate::game_loop::helpers::send_message(world, client_id, "Experience gain is disabled.");
    }
    crate::game_loop::character::skill_transfer::on_enter_world(world, object_id);
    crate::game_loop::clans::mission::on_login(world, object_id);
    crate::game_loop::automation::play::on_login(world, client_id, object_id);
    crate::game_loop::social::mentoring::on_enter_world(world, object_id);
    crate::game_loop::items::premium_items::on_enter_world(world, client_id, object_id);
    crate::game_loop::commerce::offline_trade::on_enter_world(world, object_id);
    crate::game_loop::character::pc_cafe::on_enter_world(world, object_id);
    // Every worn shadow item spends a point of mana on login, so it cannot be
    // parked at the character screen to last forever.
    item_mana::on_enter_world(world, object_id);
    crate::game_loop::items::life_time::on_enter_world(world, object_id);
    crate::game_loop::items::conditions::on_enter_world(world, object_id);
    crate::game_loop::moderation::petition::on_enter_world(world, object_id);
    crate::game_loop::moderation::bot_report::on_enter_world(world, object_id);
    if world
        .objects
        .get_component::<data::model::Player>(&object_id)
        .is_some_and(|p| p.clan_join_expiry_time > world.now_millis())
    {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            server_packets::sm_ids::YOU_HAVE_RECENTLY_BEEN_DISMISSED_FROM_A_CLAN_YOU_ARE_NOT_ALLOWED_TO_JOIN_ANOTHER_CLAN_FOR_24_HR,
        );
    }
    crate::game_loop::upkeep::birthday::on_enter_world(world, object_id);
    crate::game_loop::skills::ability::send_ap_skill_list(world, object_id);
    if world.cfg.general.world_chat_enabled {
        let left =
            crate::game_loop::social::chat::channels::world_chat_points_left(world, object_id);
        send_to_client(world, client_id, server_packets::ex_world_chat_cnt(left));
    }

    if is_dead(world, object_id) {
        let opts = crate::game_loop::death::die_options(world, object_id);
        send_to_client(world, client_id, server_packets::die(object_id, opts));
    }

    crate::game_loop::siege::leave_battlefield_on_login(world, object_id);

    if let Some(p) = world
        .objects
        .get_component_mut::<data::model::Player>(&object_id)
    {
        p.entered_world = true;
    }
}

/// The part of the restore that needs the live player, run before its session
/// is registered, so it sends nothing.
pub(crate) fn restore_char_data(world: &mut World, object_id: i32) {
    crate::game_loop::stats::options::apply_equipped_item_options(world, object_id);
    crate::game_loop::items::enchant_options::apply_equipped(world, object_id);
    crate::game_loop::items::ensoul::apply_equipped(world, object_id);
    crate::game_loop::items::agathion::apply_equipped(world, object_id);
    crate::game_loop::items::item_skills::apply_at_enter_world(world, object_id);
    crate::game_loop::character::henna::grant_worn_skills(world, object_id);
    crate::game_loop::character::henna::schedule_worn_expiries(
        world,
        object_id,
        commons::util::now_millis(),
    );
    crate::game_loop::character::subclass::restore_dual_skills(world, object_id);
    crate::game_loop::skills::ability::check_ability_skill_count(world, object_id);
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, object_id);
    crate::game_loop::stats::weight::refresh_weight_penalty(world, object_id);
    crate::game_loop::skills::expertise::refresh_expertise_penalty(world, object_id);
}

pub(in crate::game_loop) fn show_clan_notice_at_login(
    world: &mut World,
    client_id: u32,
    object_id: i32,
) {
    let notice = clan_of(world, object_id)
        .and_then(|clan_id| world.clan_notices.get(&clan_id).cloned())
        .and_then(|(enabled, text)| enabled.then_some(text));
    let Some(text) = notice else {
        show_server_news(world, client_id, object_id);
        return;
    };
    let Some(clan_id) = clan_of(world, object_id) else {
        return;
    };
    let clan_name = clan_name_or_empty(world, clan_id);
    let Some(html) = crate::game_loop::helpers::read_htm_for(
        world,
        object_id,
        format!("{}data/html/clanNotice.htm", world.data.root),
    ) else {
        return;
    };
    let text = crate::game_loop::clans::announce::sanitised_notice(&text);
    let html = html.replace("%clan_name%", &clan_name).replace(
        "%notice_text%",
        &text.replace("\r\n", "<br>").replace('\n', "<br>"),
    );
    // The notice text is the clan's, so none of its actions are recorded as
    // valid bypasses.
    crate::game_loop::helpers::send_html_unvalidated(
        world,
        client_id,
        server_packets::npc_html_message(0, &html),
    );
}

fn show_server_news(world: &World, client_id: u32, object_id: i32) {
    if !world.cfg.general.show_server_news {
        return;
    }
    let Some(html) = crate::game_loop::helpers::read_htm_for(
        world,
        object_id,
        format!("{}data/html/servnews.htm", world.data.root),
    ) else {
        return;
    };
    send_to_client(world, client_id, server_packets::npc_html_message(0, &html));
}

/// Takes the whole `World` so the player enters `player_regions` in the same
/// step: without that entry it is invisible to every broadcast.
pub(crate) fn spawn_into(bundle: PlayerData, world: &mut World) {
    let object_id = bundle.player.object_id;
    let region = bundle.region.0;
    world.objects.spawn(
        bundle.player.object_id,
        (
            bundle.player,
            (
                bundle.position,
                bundle.region,
                bundle.vitals,
                bundle.player_vitals,
                bundle.base_stats,
                bundle.speeds,
                bundle.collision,
                bundle.combat,
            ),
            (
                bundle.inventory,
                bundle.skills,
                bundle.shortcuts,
                bundle.macros,
                bundle.friends,
                bundle.quests,
                AttackState::default(),
                TargetRef::default(),
                ClientPos::default(),
                bundle.buffs,
                bundle.stat_modifiers,
                (bundle.reuses, bundle.item_reuses),
                data::model::components::space::ZoneFlags::default(),
                (bundle.expertise_penalty, bundle.weight_penalty),
                data::model::components::combat::PvpState::default(),
            ),
            (
                bundle.warehouse,
                bundle.freight,
                data::model::components::skills::ClanSkills::default(),
                data::model::components::skills::OptionSkills::default(),
                data::model::components::skills::OptionTriggers::default(),
                bundle.skill_enchants,
                bundle.henna,
                (bundle.recipe_book, bundle.class_bank),
                bundle.variables,
                bundle.daily_missions,
                bundle.account_variables,
                (bundle.friend_memos, bundle.contacts, bundle.premium_items),
                bundle.pets,
                bundle.pet_inventory,
                (bundle.summons, bundle.summon_effects),
            ),
        ),
    );
    world.index_player(object_id, region);
}
