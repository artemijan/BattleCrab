//! The pieces Java's arena events (`TeamVsTeam/TvT.java`, its copy
//! `CaptureTheFlag/CtF.java`, and `Deathmatch/Deathmatch.java`) write out
//! identically: `canRegister`, the manager's `BuffHeal` service, the screen
//! banners, the freeze/thaw, the scoreboard packet, the zone random point and
//! the `AntiFeedManager` IP gate. Each event keeps its own state
//! (`world.events.tvt` / `ctf` / `deathmatch`) and passes the roster in.

use std::collections::HashMap;

use crate::game_loop::client::user_commands::in_combat;
use crate::game_loop::helpers;
use crate::game_loop::space::instances;
use crate::model::Player;
use crate::model::components::player::FishingSession;
use crate::network::server_packets as sp;
use crate::world::World;

/// `ExShowScreenMessage.TOP_CENTER`.
pub(crate) const TOP_CENTER: i32 = 2;

/// The countdown timers' names (`"10"`..`"1"`), indexed by seconds left − 1.
pub(crate) const COUNTDOWN: [&str; 10] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"];

/// `eventStart`'s `warnings` — minutes left at each `RegistrationWarn`.
pub(crate) const REGISTRATION_WARNINGS: [u64; 6] = [10, 5, 4, 3, 2, 1];

/// The `RegistrationWarn:<minutes>` timer name for one of
/// [`REGISTRATION_WARNINGS`].
pub(crate) fn registration_warn_timer(minutes: u64) -> &'static str {
    match minutes {
        10 => "RegistrationWarn:10",
        5 => "RegistrationWarn:5",
        4 => "RegistrationWarn:4",
        3 => "RegistrationWarn:3",
        2 => "RegistrationWarn:2",
        _ => "RegistrationWarn:1",
    }
}

/// Java's per-event `FIGHTER_BUFFS` / `MAGE_BUFFS` (both events carry the same
/// two lists).
const FIGHTER_BUFFS: &[(i32, i32)] = &[
    (4322, 1), // Wind Walk
    (4323, 1), // Shield
    (5637, 1), // Magic Barrier
    (4324, 1), // Bless the Body
    (4325, 1), // Vampiric Rage
    (4326, 1), // Regeneration
    (5632, 1), // Haste
];
const MAGE_BUFFS: &[(i32, i32)] = &[
    (4322, 1), // Wind Walk
    (4323, 1), // Shield
    (5637, 1), // Magic Barrier
    (4328, 1), // Bless the Soul
    (4329, 1), // Acumen
    (4330, 1), // Concentration
    (4331, 1), // Empower
];

/// Java `canRegister(player)`, gate for gate in Java's order (the first
/// failing gate's message is the one the player sees). `roster` is the
/// event's `PLAYER_LIST`.
pub(crate) fn can_register(
    world: &mut World,
    client_id: u32,
    player: i32,
    roster: &[i32],
    (min_level, max_level): (i32, i32),
    max_count: usize,
) -> bool {
    let refuse = |world: &World, lines: &[&str]| {
        for line in lines {
            helpers::send_message(world, client_id, line);
        }
        false
    };
    if roster.contains(&player) {
        return refuse(world, &["You are already registered on this event."]);
    }
    let Some((level, reputation, cursed, already_reg, flying, transformed)) =
        world.objects.get_component::<Player>(&player).map(|p| {
            (
                p.level,
                p.reputation,
                p.cursed_weapon_equipped_id != 0,
                p.registered_on_event,
                p.is_flying(),
                p.transform_id != 0,
            )
        })
    else {
        return false;
    };
    if level < min_level {
        return refuse(world, &["Your level is too low to participate."]);
    }
    if level > max_level {
        return refuse(world, &["Your level is too high to participate."]);
    }
    if already_reg {
        return refuse(world, &["You are already registered on an event."]);
    }
    if roster.len() >= max_count {
        return refuse(
            world,
            &["There are too many players registered on the event."],
        );
    }
    if flying {
        return refuse(world, &["You cannot register on the event while flying."]);
    }
    if transformed {
        return refuse(
            world,
            &["You cannot register on the event while on a transformed state."],
        );
    }
    if !crate::game_loop::stats::weight::is_inventory_under_80(world, player) {
        return refuse(
            world,
            &[
                "There are too many items in your inventory.",
                "Try removing some items.",
            ],
        );
    }
    // `getWeightPenalty() != 0` — *any* penalty band, not just overloaded.
    if crate::game_loop::stats::weight::current_penalty(world, player) != 0 {
        return refuse(
            world,
            &[
                "Your invetory weight has exceeded the normal limit.",
                "Try removing some items.",
            ],
        );
    }
    if cursed || reputation < 0 {
        return refuse(world, &["People with bad reputation can't register."]);
    }
    if crate::game_loop::combat::duel::is_in_duel(world, player) {
        return refuse(world, &["You cannot register while on a duel."]);
    }
    // `isInOlympiadMode() || OlympiadManager.isRegistered(player)`: a noble
    // already fighting a bout is not in the waiting list, so both are asked.
    if world.olympiad.in_competition.contains(&player) || world.olympiad.is_registered(player) {
        return refuse(
            world,
            &["You cannot participate while registered on the Olympiad."],
        );
    }
    // `isInInstance()` — the overworld is instance 0.
    if helpers::instance_of(world, player) != 0 {
        return refuse(world, &["You cannot register while in an instance."]);
    }
    // `isInSiege() || isInsideZone(SIEGE)` — Java checks both, and they are not
    // the same question: the first is "a siege I take part in is running", the
    // second is "I am standing on castle ground" even in peacetime.
    let in_siege_zone = crate::game_loop::space::zones::has_zone_flag(
        world,
        player,
        crate::data::zone_data::ZoneKind::Siege,
    );
    if crate::game_loop::combat::pvp::is_in_siege(world, player) || in_siege_zone {
        return refuse(world, &["You cannot register while on a siege."]);
    }
    if is_fishing(world, player) {
        return refuse(world, &["You cannot register while fishing."]);
    }
    true
}

/// Java `onEvent("BuffHeal")`: for a participant or a GM, the class's buff set
/// cast by the clicked manager plus `fullRestore()`; in combat, the
/// `manager-combat.html` refusal instead.
pub(crate) fn buff_heal(world: &mut World, player: i32) -> Option<String> {
    if !is_on_event(world, player)
        && !world
            .objects
            .get_component::<Player>(&player)
            .is_some_and(|p| p.is_gm(&world.data))
    {
        return None;
    }
    if in_combat(world, player) {
        return Some("manager-combat.html".to_string());
    }
    let manager = clicked_npc(world, player)?;
    let class_id = world
        .objects
        .get_component::<Player>(&player)
        .map_or(0, |p| p.class_id);
    let is_mage = world.data.categories.contains("BEGINNER_MAGE", class_id);
    for &skill in if is_mage { MAGE_BUFFS } else { FIGHTER_BUFFS } {
        crate::game_loop::npc::support_magic::cast_from_npc(world, manager, player, skill);
    }
    // `fullRestore()` — HP/MP/CP to max. CP lives on its own player-only
    // component.
    let mut updates = Vec::new();
    if let Some(vitals) = world
        .objects
        .get_component_mut::<crate::model::components::stats::Vitals>(&player)
    {
        vitals.cur_hp = f64::from(vitals.max_hp);
        vitals.cur_mp = f64::from(vitals.max_mp);
        updates.push((sp::status_update_type::CUR_HP, vitals.max_hp));
        updates.push((sp::status_update_type::CUR_MP, vitals.max_mp));
    }
    if let Some(pv) = world
        .objects
        .get_component_mut::<crate::model::components::stats::PlayerVitals>(&player)
    {
        pv.cur_cp = f64::from(pv.max_cp);
        updates.push((sp::status_update_type::CUR_CP, pv.max_cp));
    }
    helpers::send_to_player(world, player, sp::status_update(player, &updates));
    crate::game_loop::party::notify_party_vitals(world, player);
    None
}

/// The manager whose bypass this is (Java passes the clicked `npc` through).
fn clicked_npc(world: &World, player: i32) -> Option<i32> {
    world
        .objects
        .get_component::<crate::model::components::player::LastFolkNpc>(&player)
        .map(|&crate::model::components::player::LastFolkNpc(npc)| npc)
}

/// Java `sendScreenMessage(player, message, duration)`:
/// `ExShowScreenMessage(message, TOP_CENTER, duration * 1000, 0, true, false)`.
pub(crate) fn send_screen(world: &World, player: i32, text: &str, secs: i32) {
    helpers::send_to_player(
        world,
        player,
        sp::ex_show_screen_message_styled(text, TOP_CENTER, secs * 1000, 0, true, false),
    );
}

/// Java `broadcastScreenMessage` (`effect` false) and
/// `broadcastScreenMessageWithEffect` (`effect` true) to the arena instance.
pub(crate) fn broadcast_screen(
    world: &World,
    instance_id: i32,
    text: &str,
    secs: i32,
    effect: bool,
) {
    let pkt = sp::ex_show_screen_message_styled(text, TOP_CENTER, secs * 1000, 0, true, effect);
    instances::broadcast_to_instance(world, instance_id, &pkt);
}

/// Java `player.sendMessage(...)` — the plain white chat line.
pub(crate) fn send_player_message(world: &World, player: i32, text: &str) {
    helpers::send_sm_to_player(
        world,
        player,
        sp::sm_ids::S1_TEXT,
        &[sp::SmParam::Text(text.to_string())],
    );
}

/// `ExPVPMatchCCRecord(state, MapUtil.sortByValue(PLAYER_SCORES, true))` to the
/// arena: (name, score) rows, highest score first.
pub(crate) fn broadcast_scoreboard(
    world: &World,
    instance_id: i32,
    state: i32,
    scores: &HashMap<i32, i32>,
) {
    let mut rows: Vec<(String, i32)> = scores
        .iter()
        .filter_map(|(&oid, &score)| {
            world
                .objects
                .get_component::<Player>(&oid)
                .map(|p| (p.name.clone(), score))
        })
        .collect();
    rows.sort_by_key(|b| std::cmp::Reverse(b.1));
    let refs: Vec<(&str, i32)> = rows.iter().map(|(n, s)| (n.as_str(), *s)).collect();
    let pkt = sp::ex_pvp_match_cc_record(state, &refs);
    instances::broadcast_to_instance(world, instance_id, &pkt);
}

pub(crate) fn set_registered(world: &mut World, player: i32, value: bool) {
    if let Some(p) = world.objects.get_component_mut::<Player>(&player) {
        p.registered_on_event = value;
    }
}

pub(crate) fn set_on_event(world: &mut World, player: i32, value: bool) {
    if let Some(p) = world.objects.get_component_mut::<Player>(&player) {
        p.on_event = value;
    }
}

/// Java `setOnSoloEvent` — Deathmatch's every-player-for-themselves flag.
pub(crate) fn set_on_solo_event(world: &mut World, player: i32, value: bool) {
    if let Some(p) = world.objects.get_component_mut::<Player>(&player) {
        p.on_solo_event = value;
    }
}

/// The freeze and the thaw, as one call: Java's `setInvul` + `setImmobilized` +
/// `disable/enableAllSkills`, applied to the participant **and their
/// servitors** (both Essence events thaw the servitors too).
pub(crate) fn set_frozen(world: &mut World, player: i32, frozen: bool) {
    use crate::model::components::combat::{Immobilized, SkillsDisabled};

    let mut targets = vec![player];
    targets.extend(crate::game_loop::servitor::servitor_of(world, player));
    for oid in targets {
        set_invul(world, oid, frozen);
        if frozen {
            world.objects.add_components(&oid, Immobilized);
            world.objects.add_components(&oid, SkillsDisabled);
        } else {
            world.objects.remove_component::<Immobilized>(&oid);
            world.objects.remove_component::<SkillsDisabled>(&oid);
        }
    }
}

/// Java `setInvul` — presence-based `AdminFlags`, added on first use.
pub(crate) fn set_invul(world: &mut World, player: i32, value: bool) {
    helpers::update_admin_flags(world, player, |f| f.invul = value);
}

/// Java `Player.isOnEvent()`.
pub(crate) fn is_on_event(world: &World, player: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&player)
        .is_some_and(|p| p.on_event)
}

fn is_fishing(world: &World, player: i32) -> bool {
    world
        .objects
        .get_component::<FishingSession>(&player)
        .is_some_and(|f| f.is_fishing)
}

/// Registrants no longer online (Java's `isOnlineInt() != 1` sweep at the top
/// of `TeleportToArena`): gone, or in offline mode (an offline shop or
/// player, whose client is detached or null).
pub(crate) fn offline(world: &World, roster: &[i32]) -> Vec<i32> {
    roster
        .iter()
        .copied()
        .filter(|&p| {
            world.objects.get_component::<Player>(&p).is_none()
                || crate::game_loop::net::is_in_offline_mode(world, p)
        })
        .collect()
}

/// `participant.leaveParty()` — Java's `Player.leaveParty` leaves with
/// `PartyMessageType.DISCONNECTED`.
pub(crate) fn leave_party(world: &mut World, player: i32) {
    if let Some(pid) = world
        .objects
        .get_component::<crate::model::components::social::PartyRef>(&player)
        .map(|r| r.0)
    {
        crate::game_loop::party::remove_party_member(
            world,
            pid,
            player,
            crate::game_loop::party::LeaveType::Disconnected,
        );
    }
}

/// A manager page from `data/scripts/custom/events/<dir>/`.
pub(crate) fn manager_html(world: &World, viewer_oid: i32, dir: &str, file: &str) -> String {
    let root = &world.data.root;
    crate::data::htm_cache::read_htm_for(
        world,
        viewer_oid,
        format!("{root}data/scripts/custom/events/{dir}/{file}"),
    )
    .unwrap_or_default()
}

/// The `manager-register` / `manager-cancel` page with `%player_numbers%`
/// filled (Java builds these via `html.replace`). The content starts with
/// `<html>`, so the quest framework renders it inline.
pub(crate) fn count_page(
    world: &World,
    viewer_oid: i32,
    dir: &str,
    file: &str,
    count: usize,
) -> String {
    manager_html(world, viewer_oid, dir, file).replace("%player_numbers%", &count.to_string())
}

/// `AntiFeedManager.tryAddPlayer(L2EVENT_ID, player, DUALBOX_CHECK_MAX_L2EVENT_
/// PARTICIPANTS_PER_IP)` — is there room for one more entrant from this
/// player's IP? `0` means unlimited and Java skips the call entirely.
///
/// Java keeps its own per-event IP counter, incremented here and decremented on
/// `CancelParticipation`; the port instead **counts the live roster**, which
/// cannot drift out of step with it (Java's counter leaks a slot when a
/// registrant disconnects without cancelling). An offline or session-less
/// player contributes nothing, as it does not in Java either.
pub(crate) fn ip_slot_available(world: &World, player: i32, roster: &[i32]) -> bool {
    let max = world.cfg.dualbox.max_event_participants_per_ip;
    if max <= 0 {
        return true;
    }
    let Some(ip) = player_ip(world, player) else {
        // Java: `tryAddClient` returns false with no client — no IP, no entry.
        return false;
    };
    let taken = roster
        .iter()
        .filter(|&&p| player_ip(world, p).as_deref() == Some(ip.as_str()))
        .count();
    (taken as i32) < world.cfg.dualbox.event_limit_for(&ip)
}

/// A registered player's live client IP, or `None` if they have no session.
fn player_ip(world: &World, player: i32) -> Option<String> {
    helpers::client_for_player(world, player)
        .and_then(|cid| world.clients.get(&cid))
        .map(|cs| cs.addr().ip().to_string())
}

/// `ZoneForm.getRandomPoint()` of the named zone, on the ground.
pub(crate) fn random_zone_point(world: &mut World, zone: &str) -> Option<(i32, i32, i32)> {
    let territory = world
        .data
        .zone_data
        .zones
        .iter()
        .find(|z| z.name == zone)?
        .territory
        .clone();
    let (x, y) = crate::game_loop::npc::random_point_2d(&mut world.rng.borrow_mut(), &territory)?;
    Some((x, y, world.geo.get_height(x, y, territory.mid_z())))
}
