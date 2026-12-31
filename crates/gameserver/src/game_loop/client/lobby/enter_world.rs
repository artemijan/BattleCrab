//! `EnterWorld`: spawning the selected character into the world and the
//! login-time notices.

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

/// `ExShowUsm.ERTHEIA_INTRO_FOR_ERTHEIA` / `ERTHEIA_INTRO_FOR_OTHERS`.
const USM_ERTHEIA_INTRO_FOR_ERTHEIA: i32 = 147;
const USM_ERTHEIA_INTRO_FOR_OTHERS: i32 = 148;

/// Port of `EnterWorld.runImpl` (minimal): register the player in the world and
/// send `UserInfo` so the character appears with correct stats. The long tail of
/// enter-world packets (inventory, skills, shortcuts, quests, …) is deferred.
pub(crate) fn handle_enter_world(world: &mut World, client_id: u32) {
    let Some(ClientSession::Entering(s)) = world.clients.remove(&client_id) else {
        // Not in the entering state; ignore (Java gates by ENTERING).
        if let Some(cs) = world.clients.remove(&client_id) {
            world.clients.insert(client_id, cs);
        }
        return;
    };
    let (session, mut bundle) = s.into_ingame();
    apply_clan_flags(world, &mut bundle);

    let learned = reward_skills_at_load(world, &mut bundle);

    // `Player.restore` ends with `refreshOverloaded(false)` and
    // `refreshExpertisePenalty()`, before the player has a client: nothing is
    // sent, and the burst below carries the penalties.
    crate::game_loop::stats::weight::apply_at_load(world, &mut bundle);
    crate::game_loop::skills::expertise::apply_at_load(world, &mut bundle);

    // Delevel skill corrections already ran at character select
    // (`filter_skills_on_select`), so `bundle` carries the filtered skills and
    // already-correct passive stats — nothing to redo here.

    // `EnterWorld`'s faction block (off on the dist): a player of a side
    // wears its colours. Java sets them before `spawnMe`; here they go on
    // ahead of the first `UserInfo`, so the burst carries them too.
    crate::game_loop::character::good_evil::enter_world_colors(world, &mut bundle.player);
    let faction_greeting =
        crate::game_loop::character::good_evil::enter_world_greeting(world, &bundle.player);

    // `vars.remove(INTRO_VIDEO)`: the flag goes with the first login.
    let intro_video = world.cfg.character.show_intro_video
        && bundle.variables.0.remove(INTRO_VIDEO_VAR).is_some();
    let name = bundle.player.name.clone();
    let object_id = bundle.player.object_id;
    let class_id_for_log = bundle.player.class_id;
    // Take the persisted buffs off the bundle before it's consumed; they're
    // re-applied below, once the entity exists.
    let pending_buffs = std::mem::take(&mut bundle.pending_buffs);
    let illegal_skills = std::mem::take(&mut bundle.illegal_skills);
    // The player enters the store ahead of the burst, but its session joins
    // `world.clients` only after it: like Java's `Player` before
    // `setClient`, whatever the restore below sends goes nowhere.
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
    use network::enter_world as ew;
    use network::user_info::user_info;

    // The enter-world packet burst (EnterWorld.runImpl). Inventory real as
    // of G5, skills G6, shortcuts/macros G9.6, friends G10, quest lists
    // G11, henna G16, mail G30 — the henna block goes out below and the
    // unread-mail notice rides `mail::on_enter_world` at the end of the burst.
    session.send(user_info(
        &view,
        data,
        &world.cfg.character,
        crate::game_loop::character::player_info::calculate_relation(world, view.p),
    ));
    // `EnterWorld`: the vitality block only goes out when the system is on.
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
    // `MacroList.sendAllMacros` — one packet per stored macro (or one empty
    // LIST packet), in Java's position before the bookmark/item lists.
    if let Some(macros) =
        objects.get_component::<data::model::components::player::Macros>(&object_id)
    {
        for pkt in server_packets::send_all_macros(macros) {
            session.send(pkt);
        }
    }
    session.send(ew::ex_get_bookmark_info(player));
    // Every row available here: the conditions need the player in the world
    // store, so `conditions::on_enter_world` re-sends the red (and race-hidden
    // look) ones after spawn.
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
    // Java `EnterWorld` sends `HennaInfo` here, inside the burst and ahead of
    // the welcome message — with the player's real worn dyes (their stat bonus
    // is already folded into the UserInfo above).
    let empty_henna = data::model::components::skills::HennaSlots::default();
    session.send(crate::game_loop::character::henna::henna_info_packet(
        world,
        player.class_id,
        objects
            .get_component::<data::model::components::skills::HennaSlots>(&object_id)
            .unwrap_or(&empty_henna),
        variables,
    ));
    // `sendSkillList()`: the book, the item, option and agathion grants of
    // the restore, and the penalty skills set at load. Clan skills aren't
    // applied yet (the clan login hook runs after the player is registered
    // and re-sends the merged list).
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
    // Initial burst carries 0 charges/souls; a fresh login never has Force or
    // souls built up. The weight and grade penalties are the ones set at load.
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
    // A clan member gets the clan packets from `clans::on_enter_world`; the
    // clanless get the recruitment-board alarm instead.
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
    // The faction welcome, where Java says it: after the mail count, before
    // `Quest.playerEnter` and the quest list.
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
    // `L2FriendList` — the real roster (Java sends it at this spot).
    if let Some(friends) =
        objects.get_component::<data::model::components::social::Friends>(&object_id)
    {
        session.send(crate::game_loop::social::friends::l2_friend_list_packet(
            world, friends,
        ));
    }
    // `EnterWorld`'s intro video: a new character's first entry plays it,
    // Balthus Knights excepted.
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
    // `EnterWorld`: the recommendation panel state.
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

/// Clan-leader flag comes from the live clan table (Java reads it off
/// the restored `Clan` object) — fix it before the first UserInfo.
fn apply_clan_flags(world: &World, bundle: &mut PlayerData) {
    if let Some(clan) = world.clans.get(&bundle.player.clan_id) {
        bundle.player.clan_leader = clan.leader_id == bundle.player.object_id;
        bundle.player.pledge_class = data::model::clan::pledge_class_floor(
            clan.pledge_class_of(bundle.player.object_id),
            bundle.player.is_noble,
            bundle.player.is_hero,
        );
    } else {
        // Java `Player.restore`: a clanless noble holds pledge class 5, a
        // clanless hero 8.
        bundle.player.clan_leader = false;
        bundle.player.pledge_class =
            data::model::clan::pledge_class_floor(0, bundle.player.is_noble, bundle.player.is_hero);
    }
}

/// `Player.rewardSkills` on char-load: grant any reachable skills the book
/// is missing (autoGet always; with `AutoLearnSkills`, every reachable class
/// skill). Runs before the skill/shortcut burst below so both reflect the
/// grants. The player isn't in `world.objects` yet, so we apply to `bundle`.
///
/// Returns `skillCounter`, the number of skills not known before.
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
    // `getAllAvailableSkills`' `player.removeSkill(skill)` (auto-learn
    // only): the known skill and its shortcuts go, 3080-3259 excepted.
    for id in removed {
        bundle.skills.0.remove(&id);
        if !(3080..=3259).contains(&id) {
            bundle.shortcuts.0.retain(|_, sc| {
                !(sc.kind == data::model::shortcut::ShortcutType::Skill && sc.id == id)
            });
        }
    }
    // `rewardSkills`' race-tree loop: outside the count below.
    let race_skills = crate::game_loop::death::race_skill_grants(
        &world.data,
        bundle.player.race,
        bundle.player.level,
        &bundle.skills.0,
    );
    // `skillCounter`: the skills not known before, upgrades left out.
    let learned = crate::game_loop::death::new_skill_count(&granted, &bundle.skills.0);
    bundle.skills.0.extend(race_skills);
    for &(id, lvl) in &granted {
        bundle.skills.0.insert(id, lvl);
        // Memory-first: the grant and any matching shortcut level-bump land
        // in the in-memory bundle only; they persist on the next flush.
        for sc in bundle.shortcuts.0.values_mut() {
            if sc.kind == data::model::shortcut::ShortcutType::Skill && sc.id == id {
                sc.level = lvl;
            }
        }
    }
    learned
}

/// The end of the enter-world burst: register the player in the world and
/// re-send `UserInfo` (Java does both), the position, the soulshot and
/// abnormal resets, the welcome and the `giveAvailableSkills` notice.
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
    // No ExSetCompassZoneCode here: Java's EnterWorld never sends one — the
    // first revalidateZone below pushes the real code (0x08–0x0F). Sending an
    // out-of-range code (e.g. 0) leaves the client in an unknown zone state
    // where it refuses to open the world map.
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
    // `giveAvailableSkills` notice (only the `AutoLearnSkills` path shows it).
    if world.cfg.character.auto_learn_skills && learned > 0 {
        session.send(server_packets::system_message_with(
            server_packets::sm_ids::S1_2,
            &[server_packets::SmParam::Text(format!(
                "You have learned {learned} new skills."
            ))],
        ));
    }
}

/// Java `restoreSkills`' skill check reports through
/// `Util.handleIllegalPlayerAction(..., BROADCAST)`. The *finding* is made
/// in `from_char`, which runs at character select against `&GameData` and
/// has no world; reporting has to wait until there is an entity to name, so
/// it happens here, one line into enter-world.
///
/// `BROADCAST` is passed explicitly rather than through
/// `DefaultPunish` — Java hard-codes it at this call site, and it is the
/// right level: an illegal row is very often a bug or an old build's
/// leftovers rather than a player cheating, so it tells the GMs and stops.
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
            .map(|s| s.name.clone())
            .unwrap_or_default();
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

/// The login hooks once the session is in `world.clients`, in Java
/// `EnterWorld`'s order: instance restore, sweeps, buffs, the GM state, the
/// spawn broadcast, the clan / friend / quest / mail notices and the rest,
/// ending with "EnterWorld has finished".
fn run_login_hooks(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    pending_buffs: &[data::model::rows::SkillBuffRow],
) {
    use crate::game_loop::combat::pvp;
    use crate::game_loop::items::{enchant, item_mana};

    // `EnterWorld`'s instance restore (`RestorePlayerInstance`): put the player
    // back into the instance they logged out of, if it is still running.
    crate::game_loop::space::instances::restore_on_login(world, object_id);
    // `EnterWorld`: the month's Ruler of the Ceremony of Chaos.
    crate::game_loop::events::ceremony_of_chaos::on_login(world, object_id);
    // `EnterWorld`'s over-enchant sweep, before the protection window so a
    // punished login is still punished.
    enchant::over_enchant_sweep(world, object_id);
    // `EnterWorld`: `if (PLAYER_SPAWN_PROTECTION > 0) setSpawnProtection(true)`
    // — the grace period against aggressive monsters, ended by the first
    // deliberate action (`game_loop::spawn_protection`).
    crate::game_loop::combat::spawn_protection::arm(world, object_id);
    // Trandon's `onLogin`: the certification skills, never stored. A login
    // listener, so after the burst's skill list: it goes again when they
    // added anything.
    if crate::game_loop::character::certification::restore(world, object_id) {
        crate::game_loop::admin::refresh_skill_list(world, object_id);
    }
    // Java `EnterWorld`'s clan-notice popup: an enabled notice greets every
    // member at login (`data/html/clanNotice.htm`).
    show_clan_notice_at_login(world, client_id, object_id);
    // Java `restoreCharData`/`addSkill` also pumps armor-conditioned passives
    // (Spellcraft/Magician's Movement) at enter-world: a robe-wearing mystic
    // logs in with the casting/attack-speed bonus already folded in. The
    // restore ran it once; this covers the certification passives.
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, object_id);
    // Java `EnterWorld` → `restoreEffects` (buff half): the buffs the character
    // logged out with come back, each resuming the remaining time it had at
    // logout — offline time doesn't burn buff duration. Runs after the passive
    // pumps so the buff modifiers stack on top of the same base the cast-time
    // path would have seen, and before the spawn broadcast so nearby players
    // get a `CharInfo` that already carries the buffed speed and visuals.
    crate::game_loop::skills::effects::restore_persisted_buffs(world, object_id, pending_buffs);
    crate::game_loop::items::item_reuse::send_restored_groups(world, client_id, object_id);
    // `EnterWorld`: `ExBeautyItemList` when the race and sex have a list.
    crate::game_loop::character::beauty_shop::send_item_list(world, object_id);
    // Java `EnterWorld.runImpl`'s GM branch: apply the configured default GM
    // state (builder-hide / invul / invis / silence / diet) before the spawn
    // broadcast, so an invisible GM is never described to nearby players.
    if world
        .objects
        .get_component::<data::model::Player>(&object_id)
        .is_some_and(|p| p.is_gm(&world.data))
    {
        crate::game_loop::admin::apply_gm_startup(world, client_id, object_id);
    }
    // Java `spawnMe` → `World.addVisibleObject`: mutual CharInfo with every
    // player visible from the spawn region.
    crate::game_loop::space::visibility::on_enter_world(world, client_id, object_id);
    // The summons that were out at logout come back with the first action
    // (`spawn_protection::on_action_request`), not here.
    // Java `EnterWorld`, immediately after `spawnMe`: a character who logged
    // out wielding a cursed weapon comes back cursed — transform, skill and the
    // `isCursedWeaponEquipped()` flag every gate reads. Also sweeps a leftover
    // Zariche/Akamanah out of the bag of someone no longer cursed.
    crate::game_loop::items::cursed_weapon::on_enter_world(world, client_id, object_id);
    // Schedule the first periodic autosave (Java `PlayerAutoSaveTaskManager.add`)
    // one interval out; `game_loop::autosave_tick` flushes and reschedules it.
    let due = world.tick + world.cfg.character.character_data_store_interval_ticks;
    world.player_autosave_due.insert(object_id, due);
    // Java `restore` → `startRecoGiveTask`: the per-player fixed-rate task that
    // hands out recommendations-to-give (10 after 2 h, then 1 hourly).
    crate::game_loop::character::reco::start_reco_give_task(world, object_id);
    crate::game_loop::siege::set_side_on_login(world, object_id);
    // Java `EnterWorld` → `player.revalidateZone(true)` — initial zone set +
    // compass code at the spawn point.
    crate::game_loop::space::zones::revalidate_zone(world, object_id, true);
    // Pledge window to the member + online ping to the rest of the clan.
    crate::game_loop::clans::on_enter_world(world, client_id, object_id);
    // `EnterWorld.notifySponsorOrApprentice` — tell the other half of an
    // academy mentorship that their partner is on.
    crate::game_loop::clans::academy::notify_partner_on_login(world, object_id);
    // "Your friend just logged in" to online friends — after the clan and
    // sponsor notices, as in Java; `FriendStatus(ONLINE)` follows in the
    // `onPlayerEnter` block below.
    crate::game_loop::social::friends::on_enter_world(world, object_id);
    // Re-apply Olympiad hero status to a crowned character.
    crate::game_loop::olympiad::on_enter_world(world, object_id);
    // `EnterWorld`: `player.updatePvpTitleAndColor(false)` — a returning player
    // wears the rung their PvP count already earned, without a broadcast (the
    // enter-world burst carries it).
    pvp::update_pvp_title_and_color(world, object_id, false);
    // Re-apply / lift jail (Java `JailHandler.onPlayerLogin`, G31).
    crate::game_loop::moderation::punishment::on_enter_world(world, client_id, object_id);
    // Unread-mail badge + the "you have mail" notice (G30).
    crate::game_loop::mail::on_enter_world(world, object_id);
    // `Player.onPlayerEnter` → `startWarnUserTakeBreak`.
    crate::game_loop::character::take_break::start(world, object_id);
    // `onPlayerEnter` → `notifyFriends(FriendStatus.MODE_ONLINE)`.
    crate::game_loop::social::friends::notify_online(world, object_id);
    // `Player.onPlayerEnter`: the zones' `onPlayerLoginInside` (a long absence
    // from a boss lair ends in town), then the `ON_PLAYER_LOGIN` listeners —
    // the tutorial window's entry point (it queues its own 26 s timer).
    let last_access = world
        .objects
        .get_component::<data::model::Player>(&object_id)
        .map_or(0, |p| p.last_access);
    crate::game_loop::space::zones::on_player_login_inside(world, object_id, last_access);
    crate::game_loop::quests::notify_login(world, client_id, object_id);
    // …and `PremiumManager`'s: the premium flag (`ExBrPremiumState`).
    crate::game_loop::admin::premium::on_enter_world(world, object_id);
    crate::game_loop::upkeep::announcements::show(world, client_id, object_id);
    crate::game_loop::upkeep::restart::send_login_notice(world, client_id);
    // `EnterWorld`'s `.expoff` notice.
    if crate::game_loop::helpers::player_var(world, object_id, "EXPOFF") == Some("true") {
        crate::game_loop::helpers::send_message(world, client_id, "Experience gain is disabled.");
    }
    // SkillTransfer's login listener (with `SkillCheckEnable`).
    crate::game_loop::character::skill_transfer::on_enter_world(world, object_id);
    // The `loginmonth` and `loginweekend` daily missions, on the same event.
    crate::game_loop::clans::mission::on_login(world, object_id);
    // `AutoPlay`'s `ON_PLAYER_LOGIN`: the saved panel, and `ResumeAutoPlay`.
    crate::game_loop::automation::play::on_login(world, client_id, object_id);
    // `OnPlayerMenteeStatus` / `OnPlayerMentorStatus`, right after the login
    // event.
    crate::game_loop::social::mentoring::on_enter_world(world, object_id);
    // `EnterWorld`: Dimensional Merchant items waiting → `ExNotifyPremiumItem`.
    crate::game_loop::items::premium_items::on_enter_world(world, client_id, object_id);
    // Java `EnterWorld`'s `onTransaction(player, true, false)`: this character
    // is back for real, so whatever offline-shop rows it left behind go away.
    crate::game_loop::commerce::offline_trade::on_enter_world(world, object_id);
    // `PcCafePointsManager.run(player)` — arm the retail-like PA-point timer.
    crate::game_loop::character::pc_cafe::on_enter_world(world, object_id);
    // Java `EnterWorld`'s inventory sweep: every *worn* shadow item spends a
    // point of mana on login and re-arms its 60 s beat, so a shadow weapon
    // can't be parked at the character screen to make it last forever.
    item_mana::on_enter_world(world, object_id);
    // …and its `isTimeLimitedItem` half: what expired while away goes now.
    crate::game_loop::items::life_time::on_enter_world(world, object_id);
    // The item rows `Item.isAvailable()` draws red, now the player is spawned.
    crate::game_loop::items::conditions::on_enter_world(world, object_id);
    // `PetitionManager.checkPetitionMessages`: a pending consultation replays.
    crate::game_loop::moderation::petition::on_enter_world(world, object_id);
    // `PlayerStat.setStartingExp` — the bot report's "no XP since connecting".
    crate::game_loop::moderation::bot_report::on_enter_world(world, object_id);
    // `if (getClanJoinExpiryTime() > currentTimeMillis())`: still under the
    // penalty of a recent dismissal.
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
    // `checkBirthDay`: the day's greeting, or the countdown to it.
    crate::game_loop::upkeep::birthday::on_enter_world(world, object_id);
    // `ExAcquireAPSkillList` and, with world chat on, `ExWorldChatCnt`.
    crate::game_loop::skills::ability::send_ap_skill_list(world, object_id);
    if world.cfg.general.world_chat_enabled {
        let left =
            crate::game_loop::social::chat::channels::world_chat_points_left(world, object_id);
        send_to_client(world, client_id, server_packets::ex_world_chat_cnt(left));
    }

    // Java `EnterWorld`: a character that logged out dead comes back dead —
    // re-open the death dialog.
    if is_dead(world, object_id) {
        // Java re-sends the same `Die` the death itself built, so a character
        // who logged out dead comes back to the *same* restart buttons.
        let opts = crate::game_loop::death::die_options(world, object_id);
        send_to_client(world, client_id, server_packets::die(object_id, opts));
    }

    crate::game_loop::siege::leave_battlefield_on_login(world, object_id);

    // "EnterWorld has finished."
    if let Some(p) = world
        .objects
        .get_component_mut::<data::model::Player>(&object_id)
    {
        p.entered_world = true;
    }
}

/// The half of Java's `Player.restore` that needs the live player, run before
/// its session is registered, so it sends nothing (Java's `Player.sendPacket`
/// does nothing while `_client` is null): `Inventory.restore`'s equip
/// listeners (`applyItemSkills`: item skills, enchant options, soul
/// crystals, agathion charms, runes) and the augment bonuses, then
/// `restoreCharData`'s dye skills, dual-class skills and ability check, then
/// `recalculateStats(false)`, `refreshOverloaded(false)` and
/// `refreshExpertisePenalty()`. The EnterWorld burst that follows reads it
/// all off the live player.
///
/// The penalties were already set on the bundle at load
/// (`expertise::apply_at_load`, `weight::apply_at_load`); the refreshes
/// here move them only when a grant above did (an Expertise rune's
/// `CrystalGradeModify`, a weight-limit item).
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

/// Java `EnterWorld`'s `showClanNotice` block: a clan member whose clan has
/// its notice enabled gets `clanNotice.htm` as a popup, newlines folded to
/// `<br>` exactly as Java does.
pub(in crate::game_loop) fn show_clan_notice_at_login(
    world: &mut World,
    client_id: u32,
    object_id: i32,
) {
    let notice = clan_of(world, object_id)
        .and_then(|clan_id| world.clan_notices.get(&clan_id).cloned())
        .and_then(|(enabled, text)| enabled.then_some(text));
    let Some(text) = notice else {
        // Java's `else if (Config.SERVER_NEWS)`: the news page is the
        // *alternative* to a clan notice, so a player whose clan has one set
        // never sees the news however the key is configured.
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
    // `Clan.getNotice()`: the text goes through the bypass check and the tag
    // strip before it reaches the popup, so a notice cannot carry markup.
    let text = crate::game_loop::clans::announce::sanitised_notice(&text);
    let html = html.replace("%clan_name%", &clan_name).replace(
        "%notice_text%",
        &text.replace("\r\n", "<br>").replace('\n', "<br>"),
    );
    // `notice.disableValidation()`: the notice text is the clan's, so none of
    // its actions are recorded.
    crate::game_loop::helpers::send_html_unvalidated(
        world,
        client_id,
        server_packets::npc_html_message(0, &html),
    );
}

/// `EnterWorld`'s `Config.SERVER_NEWS` branch: `html/servnews.htm`, shown only
/// to a player with no clan notice waiting.
fn show_server_news(world: &World, client_id: u32, object_id: i32) {
    if !world.cfg.general.show_server_news {
        return;
    }
    let Some(html) = crate::game_loop::helpers::read_htm_for(
        world,
        object_id,
        format!("{}data/html/servnews.htm", world.data.root),
    ) else {
        // Java's `if (serverNews != null)` — a missing file is silent.
        return;
    };
    send_to_client(world, client_id, server_packets::npc_html_message(0, &html));
}

/// Spawn into the world registry (Java `World.addObject` at EnterWorld).
///
/// Takes the whole `World`, not just the store, so the new player lands in
/// `World.player_regions` in the same step it lands in the ECS — an entity
/// spawned without its index entry is invisible to every broadcast.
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
