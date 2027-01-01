use super::client_for_player;
use crate::game_loop::session::ClientSession;
use crate::game_loop::world::World;
use data::model;
use data::model::Player;
use network::server_packets::{self, SmParam, sm_ids, system_message_with};

/// An html page records its actions in the player's html action registry on the
/// way out.
pub(crate) fn send_to_client(world: &World, client_id: u32, packet: Vec<u8>) {
    send_html_checked(world, client_id, packet, true);
}

/// For a page whose actions must not be recorded (the `EnterWorld` clan notice,
/// the hero diary): its scope is cleared.
pub(crate) fn send_html_unvalidated(world: &World, client_id: u32, packet: Vec<u8>) {
    send_html_checked(world, client_id, packet, false);
}

fn send_html_checked(world: &World, client_id: u32, packet: Vec<u8>, validate: bool) {
    if let Some(&opcode) = packet.first() {
        crate::game_loop::client::dispatch::log_server_packet(world, opcode);
    }
    if let Some(cs) = world.clients.get(&client_id) {
        if let Some(cache) = cs.html_actions() {
            cache.borrow_mut().on_send(&packet, validate);
        }
        cs.send(packet);
    }
}

/// No-op for an offline player. Whatever is sent to a decoy goes to its owner.
pub(crate) fn send_to_player(world: &World, player_object_id: i32, packet: Vec<u8>) {
    if let Some(cid) = client_for_player(world, player_object_id) {
        send_to_client(world, cid, packet);
    } else if let Some(owner) = crate::game_loop::npc::decoy::owner_of(world, player_object_id)
        && let Some(cid) = client_for_player(world, owner)
    {
        send_to_client(world, cid, packet);
    }
}

pub(crate) fn send_any_to_player(world: &World, player_object_id: i32, packet: Option<Vec<u8>>) {
    if let Some(packet) = packet {
        send_to_player(world, player_object_id, packet);
    }
}

pub(crate) fn send_to_each(world: &World, players: impl IntoIterator<Item = i32>, packet: &[u8]) {
    for player in players {
        send_to_player(world, player, packet.to_vec());
    }
}

pub(crate) fn send_sm_to_client(world: &World, client_id: u32, id: i16, params: &[SmParam]) {
    send_to_client(world, client_id, system_message_with(id, params));
}

pub(crate) fn send_sm_to_player(world: &World, player: i32, id: i16, params: &[SmParam]) {
    send_to_player(world, player, system_message_with(id, params));
}

pub(crate) fn send_sm_bare_to_client(world: &World, client_id: u32, message_id: i16) {
    send_sm_to_client(world, client_id, message_id, &[]);
}

pub(crate) fn send_sm_bare_to_player(world: &World, player_object_id: i32, message_id: i16) {
    send_sm_to_player(world, player_object_id, message_id, &[]);
}

fn text_message(text: &str) -> Vec<u8> {
    system_message_with(sm_ids::S1_2, &[SmParam::Text(text.to_string())])
}

pub(crate) fn send_message(world: &World, client_id: u32, text: &str) {
    send_to_client(world, client_id, text_message(text));
}

pub(crate) fn send_text(world: &World, player_object_id: i32, text: &str) {
    send_to_player(world, player_object_id, text_message(text));
}

pub(crate) fn announce_to_all_online(world: &World, text: &str) {
    let packet =
        server_packets::creature_say(0, data::enums::ChatType::Announcement, "", text, None);
    world.broadcast_to_all_online(&packet);
    crate::game_loop::social::chat::snoop::mirror_say_to_all_online(world, &packet);
}

/// Every `SkillList` resend must go through here, or clan skills fall off the
/// list.
pub(crate) fn skill_list_packet(world: &World, object_id: i32) -> Option<Vec<u8>> {
    skill_list_rows(world, object_id).map(|rows| network::enter_world::skill_list_from_rows(&rows))
}

/// The client shows the skills in this order: as the class learns them, then
/// those of no class tree (clan, item, certification).
pub(crate) fn skill_list_rows(
    world: &World,
    object_id: i32,
) -> Option<Vec<network::enter_world::SkillListRow>> {
    let mut rows = unordered_skill_list_rows(world, object_id)?;
    if let Some(player) = world.objects.get_component::<Player>(&object_id) {
        let order = world.data.skill_trees.learn_order(player.class_id);
        rows.sort_by_key(|r| order.get(&r.id).copied().unwrap_or((usize::MAX, 0)));
    }
    Some(rows)
}

fn unordered_skill_list_rows(
    world: &World,
    object_id: i32,
) -> Option<Vec<network::enter_world::SkillListRow>> {
    use data::model::components::skills::{ClanSkills, OptionSkills, SkillBook, SkillEnchants};
    let book = world.objects.get_component::<SkillBook>(&object_id)?;
    let empty = ClanSkills::default();
    let clan = world
        .objects
        .get_component::<ClanSkills>(&object_id)
        .unwrap_or(&empty);
    let no_options = OptionSkills::default();
    let options = world
        .objects
        .get_component::<OptionSkills>(&object_id)
        .unwrap_or(&no_options);
    // Grade and weight penalties are pump buffs outside the skill book, so they
    // are added here.
    let ep = world
        .objects
        .get_component::<data::model::components::stats::ExpertisePenalty>(&object_id)
        .copied()
        .unwrap_or_default();
    let weight = world
        .objects
        .get_component::<data::model::components::stats::WeightPenalty>(&object_id)
        .map_or(0, |w| w.level);
    let with_penalty;
    let options = if ep.weapon > 0 || ep.armor > 0 || weight > 0 {
        let mut o = options.clone();
        for (id, level) in [
            (
                crate::game_loop::skills::expertise::WEAPON_GRADE_PENALTY,
                ep.weapon,
            ),
            (
                crate::game_loop::skills::expertise::ARMOR_GRADE_PENALTY,
                ep.armor,
            ),
            (
                crate::game_loop::stats::weight::WEIGHT_PENALTY_SKILL,
                weight,
            ),
        ] {
            if level > 0 {
                o.0.insert(id, level);
                o.1.remove(&id);
            }
        }
        with_penalty = o;
        &with_penalty
    } else {
        options
    };
    let no_enchants = SkillEnchants::default();
    let enchants = world
        .objects
        .get_component::<SkillEnchants>(&object_id)
        .unwrap_or(&no_enchants);
    let reputation_negative = world
        .objects
        .get_component::<Player>(&object_id)
        .and_then(|p| world.clans.get(&p.clan_id))
        .is_some_and(|c| c.reputation_score < 0);
    if let Some(transform_ids) =
        crate::game_loop::admin::transforms::transform_skill_ids(world, object_id)
    {
        let shown = |skills: &rustc_hash::FxHashMap<i32, i32>| {
            skills
                .iter()
                .filter(|&(&id, &level)| {
                    transform_ids.contains(&id)
                        || world.data.skill_data.get(id, level).is_some_and(|s| {
                            s.operate_type == data::model::skill::target::OperateType::Passive
                        })
                })
                .map(|(&id, &level)| (id, level))
                .collect()
        };
        return Some(network::enter_world::skill_list_rows(
            &SkillBook(shown(&book.0)),
            enchants,
            &ClanSkills(shown(&clan.0)),
            &OptionSkills(shown(&options.0), options.1.clone()),
            reputation_negative,
            &world.data,
        ));
    }
    Some(network::enter_world::skill_list_rows(
        book,
        enchants,
        clan,
        options,
        reputation_negative,
        &world.data,
    ))
}

pub(crate) fn send_etc_status_update(world: &World, object_id: i32) {
    use data::model::components::player::AdminFlags;
    use data::model::components::stats::ExpertisePenalty;

    let Some(client_id) = client_for_player(world, object_id) else {
        return;
    };
    let ep = world
        .objects
        .get_component::<ExpertisePenalty>(&object_id)
        .copied()
        .unwrap_or_default();
    // Bit 0x01: message refusal, chat ban or silence.
    let silence = world
        .objects
        .get_component::<AdminFlags>(&object_id)
        .is_some_and(|f| f.silence || f.message_refusal)
        || crate::game_loop::moderation::punishment::is_chat_banned(world, object_id);
    let (charges, souls) = world
        .objects
        .get_component::<Player>(&object_id)
        .map_or((0, 0), |p| (p.charges, p.souls));
    let wp = world
        .objects
        .get_component::<model::components::stats::WeightPenalty>(&object_id)
        .map_or(0, |w| w.level);
    // Bit 0x02: inside a danger area.
    let danger = world
        .objects
        .get_component::<model::components::space::ZoneFlags>(&object_id)
        .is_some_and(|f| f.danger_area);
    // Bit 0x04: holds the Charm of Courage.
    let charm = world
        .objects
        .has_component::<model::components::player::CharmOfCourage>(&object_id);
    let mask = u8::from(silence) | if danger { 0x02 } else { 0 } | if charm { 0x04 } else { 0 };
    if let Some(cs) = world.clients.get(&client_id) {
        cs.send(network::enter_world::etc_status_update(
            charges, souls, wp, ep.weapon, ep.armor, mask,
        ));
    }
}

pub(crate) fn disconnect_player(world: &mut World, target: i32) {
    let Some(tcid) = client_for_player(world, target) else {
        return;
    };
    if let Some(ClientSession::InGame(session)) = world.clients.remove(&tcid) {
        crate::game_loop::net::store_and_remove_player(world, target);
        session.send(server_packets::leave_world());
    }
}

pub(crate) fn kick_client(world: &mut World, client_id: u32) {
    match world.player_oid(client_id) {
        Some(oid) => disconnect_player(world, oid),
        None => {
            if let Some(session) = world.clients.remove(&client_id) {
                session.send(server_packets::leave_world());
            }
        }
    }
}
/// The client locks input after an action until it gets a reply, so every early
/// return in a request handler must send this.
pub(crate) fn send_action_failed(world: &World, client_id: u32) {
    send_to_client(world, client_id, server_packets::action_failed());
}

pub(crate) fn send_sm_and_action_failed(
    world: &World,
    client_id: u32,
    message_id: i16,
    params: &[server_packets::SmParam],
) {
    if let Some(cs) = world.clients.get(&client_id) {
        cs.send(server_packets::system_message_with(message_id, params));
        cs.send(server_packets::action_failed());
    }
}
