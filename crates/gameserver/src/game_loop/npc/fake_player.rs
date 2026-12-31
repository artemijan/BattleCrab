//! With fake players off no template keeps a holder, so [`is_fake`] is false
//! for everything before any template lookup.

use crate::game_loop::character::requests;
use crate::game_loop::helpers;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::enums::ChatType;
use data::fake_player_data::{ChatSearch, FakePlayerInfo};
use data::model::components::space::Position;
use data::model::npc::Npc;
use data::model::ticks::ms_to_ticks;
use network::server_packets::{self as sp, SmParam, sm_ids};

const MIN_DELAY_MS: i32 = 5000;
const MAX_DELAY_MS: i32 = 15000;
const DENY_DELAY_MS: u64 = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DenyKind {
    Party,
    Trade,
    Duel,
    Pledge,
    Friend,
    Couple,
}

pub(crate) fn info(world: &World, npc_oid: i32) -> Option<&FakePlayerInfo> {
    // With no fake player templates, skip the template lookup on every NPC
    // info.
    if world.data.npc_data.fake_players().is_empty() {
        return None;
    }
    super::npc_template(world, npc_oid)?.fake_player.as_deref()
}

pub(crate) fn is_fake(world: &World, oid: i32) -> bool {
    info(world, oid).is_some()
}

#[derive(bevy_ecs::component::Component, Debug, Default)]
pub(crate) struct FakePlayerDrops(pub Vec<i32>);

pub(crate) fn drop_loot(world: &mut World, victim: i32, fake: i32, drops: Vec<(i32, i64)>) {
    let flying = super::npc_template(world, victim).is_some_and(|t| t.flying);
    let is_raid = super::bosses::raid_curse::gives_raid_curse(world, victim);
    for (item_id, count) in drops {
        let herb = world
            .data
            .item_data
            .get(item_id)
            .is_some_and(|t| t.ex_immediate_effect);
        let cfg = &world.cfg.character;
        let auto_looted = cfg.auto_loot_item_ids.contains(&item_id)
            || flying
            || (!herb && ((!is_raid && cfg.auto_loot) || (is_raid && cfg.auto_loot_raids)));
        if auto_looted {
        } else if cfg.auto_loot_herbs && herb {
            cast_item_skills(world, fake, item_id);
        } else if let Some(dropped) = crate::game_loop::items::ground_items::drop_item_from_npc(
            world, victim, item_id, count, fake,
        ) && world.cfg.custom_misc.fake_player_can_pickup
        {
            match world.objects.get_component_mut::<FakePlayerDrops>(&fake) {
                Some(list) => list.0.push(dropped),
                None => world
                    .objects
                    .add_components(&fake, FakePlayerDrops(vec![dropped])),
            }
        }
    }
}

fn cast_item_skills(world: &mut World, fake: i32, item_id: i32) {
    let skills: Vec<(i32, i32)> = world.data.item_data.get(item_id).map_or_default(|t| {
        t.item_skills
            .iter()
            .copied()
            .chain(
                t.typed_skills
                    .iter()
                    .filter(|s| s.kind != data::item_data::template::ItemSkillType::Normal)
                    .map(|s| (s.skill_id, s.level)),
            )
            .collect()
    });
    for (id, level) in skills {
        if let Some(skill) = crate::game_loop::skills::skill_by_id(world, id, level) {
            crate::game_loop::skills::cast::trigger_cast_at_own_target(world, fake, fake, skill);
        }
    }
    super::introduce_npc(world, fake);
}

pub(crate) fn think_pickup(world: &mut World, npc: i32) -> bool {
    let Some(&dropped) = world
        .objects
        .get_component::<FakePlayerDrops>(&npc)
        .and_then(|d| d.0.last())
    else {
        return false;
    };
    if crate::game_loop::combat::has_attack_stance(world, npc) {
        return true;
    }
    let pop = |world: &mut World| {
        if let Some(list) = world.objects.get_component_mut::<FakePlayerDrops>(&npc) {
            list.0.pop();
        }
    };
    let spot = world
        .objects
        .get_component::<data::model::components::commerce::GroundItem>(&dropped)
        .map(|g| g.item_id)
        .zip(crate::game_loop::space::position::maybe_position(
            world, dropped,
        ));
    match (
        spot,
        crate::game_loop::space::position::maybe_position(world, npc),
    ) {
        (Some((item_id, at)), Some(me)) => {
            if me.distance_2d(&at) > 50.0 {
                super::ai::move_npc_to(world, npc, at.x, at.y, at.z);
            } else {
                pop(world);
                if let Some(region) =
                    crate::game_loop::space::position::region_cell_of(world, dropped)
                {
                    crate::game_loop::net::broadcast::broadcast_near_region_in(
                        world,
                        region,
                        helpers::instance_of(world, dropped),
                        &sp::get_item(npc, dropped, at.x, at.y, at.z),
                    );
                    crate::game_loop::items::ground_items::despawn_ground_item(
                        world, dropped, region,
                    );
                }
                let herb = world
                    .data
                    .item_data
                    .get(item_id)
                    .is_some_and(|t| t.ex_immediate_effect);
                if herb {
                    cast_item_skills(world, npc, item_id);
                }
            }
        }
        _ => pop(world),
    }
    super::ai::set_running(world, npc);
    true
}

pub(crate) fn monster_auto_attackable(world: &World, attacker: i32, target: i32) -> Option<bool> {
    info(world, target)?;
    if !super::npc_template(world, target)?.is_monster() {
        return None;
    }
    let attacker_is_monster = super::npc_template(world, attacker)
        .is_some_and(data::npc_data::NpcTemplate::is_monster)
        && crate::game_loop::servitor::owner_of(world, attacker).is_none();
    Some(
        world.cfg.custom_misc.fake_player_auto_attackable
            || crate::game_loop::combat::has_attack_stance(world, target)
            || attacker_is_monster
            || script_value(world, target) > 0,
    )
}

/// Fake players do not aggro each other unless `FakePlayerAggroFPC`.
pub(crate) fn spares(world: &World, a: i32, b: i32) -> bool {
    !world.cfg.custom_misc.fake_player_aggro_fpc && is_fake(world, a) && is_fake(world, b)
}

/// 0 unflagged, 1 in combat, 2 blinking; drawn as its `PvP` flag.
fn script_value(world: &World, npc: i32) -> i32 {
    world.comp_or(npc, 0, |n: &Npc| n.script_value)
}

pub(crate) fn flag_striker(world: &mut World, striker: i32, target: i32) {
    if world.cfg.custom_misc.fake_player_auto_attackable || !is_fake(world, target) {
        return;
    }
    let player = crate::game_loop::combat::pvp::acting_player(world, striker);
    if world.objects.has_component::<data::model::Player>(&player) {
        crate::game_loop::combat::pvp::update_pvp_status(world, player);
    }
}

pub(crate) fn flag_on_strike(world: &mut World, npc: i32, target: i32) {
    if world.cfg.custom_misc.fake_player_auto_attackable || !is_fake(world, npc) {
        return;
    }
    if !(helpers::is_playable(world, target) || is_fake(world, target)) {
        return;
    }
    if script_value(world, npc) == 1 {
        return;
    }
    if let Some(n) = world
        .objects
        .get_component_mut::<data::model::npc::Npc>(&npc)
    {
        n.script_value = 1;
    }
    super::introduce_npc(world, npc);
    notify_flag_check(world, npc);
}

pub(crate) fn npc_target(world: &World, npc: i32) -> Option<i32> {
    crate::game_loop::combat::target::current(world, npc).or_else(|| {
        let attacking = world
            .objects
            .get_component::<data::model::npc::NpcAi>(&npc)
            .is_some_and(|ai| ai.intention == data::model::npc::NpcIntention::Attack);
        if !attacking {
            return None;
        }
        world
            .objects
            .get_component::<data::model::npc::AggroList>(&npc)
            .and_then(data::model::npc::AggroList::most_hated)
    })
}

pub(crate) const PVP_FLAGGING_STOP_TASK: &str = "PvpFlaggingStopTask";

fn notify_flag_check(world: &mut World, npc: i32) {
    crate::game_loop::quests::dispatch::process_quest_event(
        world,
        0,
        0,
        npc,
        PVP_FLAGGING_STOP_TASK,
        "FLAG_CHECK",
    );
}

pub(crate) fn on_killed(world: &mut World, npc: i32, killer: i32) {
    use crate::game_loop::combat::pvp;
    use data::enums::UserInfoType;
    if killer == 0 || !is_fake(world, npc) || !helpers::is_playable(world, killer) {
        return;
    }
    let player = pvp::acting_player(world, killer);
    let Some((reputation, pk_kills)) = world
        .objects
        .get_component::<data::model::Player>(&player)
        .map(|p| (p.reputation, p.pk_kills))
    else {
        return;
    };
    let (value, npc_reputation) = world
        .objects
        .get_component::<data::model::npc::Npc>(&npc)
        .map_or((0, 0), |n| (n.script_value, n.reputation));
    let cfg = &world.cfg.custom_misc;
    let (kill_karma, kill_pvp) = (cfg.fake_player_kill_karma, cfg.fake_player_kill_pvp);
    if value == 0 && npc_reputation >= 0 {
        if !kill_karma {
            return;
        }
        let gain = if crate::game_loop::servitor::owner_of(world, killer).is_some() {
            pvp::calculate_summon_karma_gain(pk_kills)
        } else {
            pvp::calculate_karma_gain(pk_kills)
        };
        pvp::set_reputation(world, player, reputation.saturating_sub(gain));
        if let Some(p) = world
            .objects
            .get_component_mut::<data::model::Player>(&player)
        {
            p.pk_kills = p.pk_kills.saturating_add(1);
        }
        crate::game_loop::character::player_info::broadcast_user_info_of(
            world,
            player,
            &[UserInfoType::Social],
        );
        crate::game_loop::items::check_item_restriction(world, player);
        if world.cfg.pvp_reward.reward_pk {
            pvp::pay_kill_reward_item(world, player, npc, false);
        }
        announce_kill(world, player, npc, true);
    } else if kill_pvp {
        if let Some(p) = world
            .objects
            .get_component_mut::<data::model::Player>(&player)
        {
            p.pvp_kills = p.pvp_kills.saturating_add(1);
        }
        crate::game_loop::character::player_info::broadcast_user_info_of(
            world,
            player,
            &[UserInfoType::Social],
        );
        if world.cfg.pvp_reward.reward_pvp {
            pvp::pay_kill_reward_item(world, player, npc, true);
        }
        announce_kill(world, player, npc, false);
    }
}

fn announce_kill(world: &World, player: i32, npc: i32, pk: bool) {
    if helpers::is_gm(world, player) {
        return;
    }
    let killer = helpers::player_name_or_empty(world, player);
    let target = object_name(world, npc).unwrap_or_default();
    crate::game_loop::combat::pvp::announce_pk_pvp(world, &killer, &target, pk);
}

pub(crate) fn on_player_killed(world: &mut World, player: i32, killer: i32) {
    if !world.cfg.custom_misc.fake_player_kill_karma || !is_fake(world, killer) {
        return;
    }
    let flagged = crate::game_loop::combat::pvp::flag_of(world, player) != 0;
    let lawful = world
        .objects
        .get_component::<data::model::Player>(&player)
        .is_some_and(|p| p.reputation >= 0);
    if flagged || !lawful {
        return;
    }
    if let Some(n) = world
        .objects
        .get_component_mut::<data::model::npc::Npc>(&killer)
    {
        n.reputation = n.reputation.saturating_sub(150);
    }
}

fn live_creatures_in_range(world: &World, npc: i32, range: f64) -> Vec<i32> {
    let (Some(region), Some(me)) = (
        crate::game_loop::space::position::region_cell_of(world, npc),
        crate::game_loop::space::position::maybe_position(world, npc),
    ) else {
        return Vec::new();
    };
    let instance = helpers::instance_of(world, npc);
    let near = |oid: i32| {
        oid != npc
            && helpers::instance_of(world, oid) == instance
            && !helpers::is_dead(world, oid)
            && crate::game_loop::space::position::maybe_position(world, oid)
                .is_some_and(|p| p.distance_3d(&me) <= range)
    };
    let mut out: Vec<i32> = world
        .players_visible_from(region)
        .filter(|&p| near(p))
        .collect();
    out.extend(
        world
            .npcs_visible_from(region)
            .into_iter()
            .filter(|&n| near(n)),
    );
    out
}

/// Takes the nearest in 2D, with no line-of-sight or aggression check.
pub(crate) fn pick_target(world: &mut World, npc: i32, aggro_range: i32) {
    let cfg = &world.cfg.custom_misc;
    let (fpc, monsters, players) = (
        cfg.fake_player_aggro_fpc,
        cfg.fake_player_aggro_monsters,
        cfg.fake_player_aggro_players,
    );
    let candidates: Vec<i32> = live_creatures_in_range(world, npc, f64::from(aggro_range))
        .into_iter()
        .filter(|&t| {
            let fake = is_fake(world, t);
            (fpc && fake)
                || (monsters
                    && !fake
                    && super::npc_template(world, t)
                        .is_some_and(data::npc_data::NpcTemplate::is_monster))
                || (players && world.objects.has_component::<data::model::Player>(&t))
        })
        .collect();
    let Some(me) = crate::game_loop::space::position::maybe_position(world, npc) else {
        return;
    };
    let mut nearest = None;
    let mut closest = f64::MAX;
    for t in candidates {
        let hating = super::ai::hate::get_hating(world, npc, t);
        let Some(at) = crate::game_loop::space::position::maybe_position(world, t) else {
            continue;
        };
        let distance = me.distance_2d(&at);
        if hating == 0.0 && closest > distance {
            nearest = Some(t);
            closest = distance;
        }
    }
    if let Some(t) = nearest
        && let Some(aggro) = world
            .objects
            .get_component_mut::<data::model::npc::AggroList>(&npc)
    {
        aggro.0.entry(t).or_default().hate += 1.0;
    }
}

pub(crate) fn notice_fake_players(world: &mut World, npc: i32, range: f64) {
    if world.data.npc_data.fake_players().is_empty() {
        return;
    }
    if is_fake(world, npc) && !world.cfg.custom_misc.fake_player_aggro_fpc {
        return;
    }
    let Some(from) = crate::game_loop::space::position::maybe_position(world, npc) else {
        return;
    };
    let peace_spared = !world.cfg.npc.alt_mob_agro_in_peace_zone
        && super::npc_template(world, npc).is_some_and(data::npc_data::NpcTemplate::is_monster);
    let seen: Vec<i32> = live_creatures_in_range(world, npc, range)
        .into_iter()
        .filter(|&t| {
            !(!is_fake(world, t)
                || helpers::is_alike_dead(world, t)
                || crate::game_loop::combat::damage_message::is_invul(world, t)
                || peace_spared
                    && crate::game_loop::space::zones::in_zone(
                        world,
                        t,
                        data::zone_data::ZoneKind::Peace,
                    )
                    && crate::game_loop::space::zones::in_no_pvp(world, t))
                && crate::game_loop::combat::target::attackable::is_auto_attackable(world, npc, t)
                && crate::game_loop::space::position::maybe_position(world, t).is_some_and(|to| {
                    crate::game_loop::space::position::can_see_object(world, npc, &from, t, &to)
                })
        })
        .collect();
    for t in seen {
        if super::ai::hate::get_hating(world, npc, t) == 0.0
            && let Some(aggro) = world
                .objects
                .get_component_mut::<data::model::npc::AggroList>(&npc)
        {
            aggro.0.entry(t).or_default().hate += 1.0;
        }
    }
}

pub(crate) fn talkable_name(world: &World, name: &str) -> Option<String> {
    let data = world.data.npc_data.fake_players();
    if !data.is_talkable(name) {
        return None;
    }
    data.proper_name(name).map(str::to_string)
}

pub(crate) fn object_name(world: &World, oid: i32) -> Option<String> {
    if let Some(p) = world.objects.get_component::<data::model::Player>(&oid) {
        return Some(p.name.clone());
    }
    super::npc_template(world, oid).map(|t| t.name.clone())
}

pub(crate) fn npc_named_in_range(world: &World, viewer: i32, name: &str, range: f64) -> bool {
    let Some(region) = crate::game_loop::space::position::region_cell_of(world, viewer) else {
        return false;
    };
    let instance = helpers::instance_of(world, viewer);
    world.npcs_visible_from(region).into_iter().any(|npc| {
        npc != viewer
            && helpers::instance_of(world, npc) == instance
            && super::npc_template(world, npc).is_some_and(|t| t.name == name)
            && crate::game_loop::space::distance::within_3d(world, viewer, npc, range)
    })
}

pub(crate) fn schedule_deny(world: &mut World, oid: i32, kind: DenyKind, name: &str) {
    requests::block_request(world, oid);
    let at = world.tick + ms_to_ticks(DENY_DELAY_MS);
    world.scheduler.schedule(
        at,
        ScheduledTask::FakePlayerDeny {
            object_id: oid,
            kind,
            name: name.to_string(),
        },
    );
}

pub(crate) fn deny(world: &mut World, oid: i32, kind: DenyKind, name: &str) {
    if world
        .objects
        .get_component::<data::model::Player>(&oid)
        .is_none()
    {
        return;
    }
    let text = || [SmParam::Text(name.to_string())];
    match kind {
        DenyKind::Party => helpers::send_sm_to_player(
            world,
            oid,
            sm_ids::THE_PLAYER_DECLINED_TO_JOIN_YOUR_PARTY,
            &[],
        ),
        DenyKind::Trade => helpers::send_sm_to_player(
            world,
            oid,
            sm_ids::C1_HAS_DENIED_YOUR_REQUEST_TO_TRADE,
            &text(),
        ),
        DenyKind::Duel => helpers::send_sm_to_player(
            world,
            oid,
            sm_ids::C1_HAS_DECLINED_YOUR_CHALLENGE_TO_A_DUEL,
            &text(),
        ),
        DenyKind::Pledge => helpers::send_sm_to_player(
            world,
            oid,
            sm_ids::S1_DID_NOT_RESPOND_INVITATION_TO_THE_CLAN_HAS_BEEN_CANCELLED,
            &text(),
        ),
        DenyKind::Friend => helpers::send_sm_to_player(
            world,
            oid,
            sm_ids::YOU_HAVE_FAILED_TO_ADD_A_FRIEND_TO_YOUR_FRIENDS_LIST,
            &[],
        ),
        DenyKind::Couple => {
            helpers::send_sm_to_player(world, oid, sm_ids::THE_COUPLE_ACTION_WAS_DENIED, &[]);
        }
    }
    requests::on_transaction_response(world, oid);
}

fn spawned_npc(world: &World, fpc_name: &str) -> Option<i32> {
    let npc_id = world
        .data
        .npc_data
        .fake_players()
        .npc_id_by_name(fpc_name)?;
    world.npcs_with_id(npc_id).first().copied()
}

pub(crate) fn send_chat(world: &World, player: i32, fpc_name: &str, message: &str) {
    let Some(npc) = spawned_npc(world, fpc_name) else {
        return;
    };
    let level = super::npc_template(world, npc).map_or(0, |t| t.level);
    let say = sp::creature_say(npc, ChatType::Whisper, fpc_name, message, Some((0, level)));
    helpers::send_to_player(world, player, say.clone());
    crate::game_loop::social::chat::snoop::mirror_say(world, player, &say);
}

pub(crate) fn manage_chat(world: &mut World, player: i32, fpc_name: &str, message: &str) {
    let delay = world.draw_range(MIN_DELAY_MS, MAX_DELAY_MS);
    let at = world.tick + ms_to_ticks(delay);
    world.scheduler.schedule(
        at,
        ScheduledTask::FakePlayerChat {
            object_id: player,
            fpc_name: fpc_name.to_string(),
            message: message.to_string(),
        },
    );
}

#[expect(
    clippy::same_functions_in_if_condition,
    reason = "every test is a fresh roll"
)]
fn pick3<'a>(world: &World, a: &'a str, b: &'a str, c: &'a str) -> &'a str {
    if world.draw(2) == 0 {
        a
    } else if world.draw(2) == 0 {
        b
    } else {
        c
    }
}

pub(crate) fn manage_response(world: &mut World, player: i32, fpc_name: &str, message: &str) {
    if world
        .objects
        .get_component::<data::model::Player>(&player)
        .is_none()
    {
        return;
    }
    let text = message.to_lowercase();
    if text.contains("can you see me")
        && let Some(npc) = spawned_npc(world, fpc_name)
    {
        let line = if crate::game_loop::space::distance::distance_2d(world, npc, player)
            .is_some_and(|d| d < 3000.0)
        {
            let pos = |oid| world.objects.get_component::<Position>(&oid).copied();
            let sees = matches!((pos(npc), pos(player)), (Some(from), Some(to))
                if crate::game_loop::space::position::can_see_object(world, npc, &from, player, &to));
            let invisible = world
                .objects
                .get_component::<data::model::components::player::AdminFlags>(&player)
                .is_some_and(|f| f.hidden);
            if sees && !invisible {
                pick3(world, "i am not blind", "of course i can", "yes")
            } else {
                pick3(
                    world,
                    "i know you are around",
                    "not at the moment :P",
                    "no, where are you?",
                )
            }
        } else {
            pick3(world, "nope, can't see you", "nope", "no")
        };
        send_chat(world, player, fpc_name, line);
        return;
    }
    let rows: Vec<_> = world
        .data
        .npc_data
        .fake_players()
        .chat()
        .iter()
        .filter(|row| row.fpc_name == fpc_name || row.fpc_name == "ALL")
        .filter(|row| {
            let first = row.search_text.first().map_or("", String::as_str);
            match row.search {
                ChatSearch::Equals => text == first,
                ChatSearch::StartsWith => text.starts_with(first),
                ChatSearch::Contains => row.search_text.iter().all(|w| text.contains(w.as_str())),
                ChatSearch::Other => false,
            }
        })
        .map(|row| row.answers.clone())
        .collect();
    for answers in rows {
        let pick = world.draw(answers.len().to_i32()).to_usize();
        if let Some(answer) = answers.get(pick) {
            send_chat(world, player, fpc_name, answer);
        }
    }
}

pub(crate) fn whisper(
    world: &mut World,
    client_id: u32,
    sender: i32,
    target: &str,
    text: &str,
) -> Option<()> {
    if !world.cfg.custom_misc.fake_players_enabled {
        return None;
    }
    let name = world
        .data
        .npc_data
        .fake_player_proper_name(target)?
        .to_string();
    if !world.data.npc_data.fake_players().is_talkable(target) {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::THAT_PLAYER_IS_NOT_ONLINE);
        return Some(());
    }
    if !world.cfg.custom_misc.fake_player_chat {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THAT_PERSON_IS_IN_MESSAGE_REFUSAL_MODE,
        );
        return Some(());
    }
    let level = world
        .objects
        .get_component::<data::model::Player>(&sender)
        .map(|p| p.level)?;
    let mask = if helpers::is_gm(world, sender) {
        0x10
    } else {
        0
    };
    let echo_name = format!("->{name}");
    let echo = sp::creature_say(
        sender,
        ChatType::Whisper,
        &echo_name,
        text,
        Some((mask, level)),
    );
    helpers::send_to_client(world, client_id, echo.clone());
    crate::game_loop::social::chat::snoop::ChatLine {
        packet: &echo,
        chat_type: ChatType::Whisper,
        name: &echo_name,
        text,
    }
    .mirror(world, sender);
    manage_chat(world, sender, &name, text);
    Some(())
}

pub(crate) fn info_bytes(world: &World, npc_oid: i32) -> Option<bytes::Bytes> {
    let fpc = info(world, npc_oid)?;
    let mut v = data::model::npc::NpcView::of(&world.objects, npc_oid)?;
    v.in_water = crate::game_loop::space::visibility::in_water_zone(world, npc_oid);
    let t = v.npc.template(&world.data)?;
    let clan = world.clans.get(&fpc.clan_id);
    let collision = super::object_info::shown_collision(world, npc_oid, t);
    let visuals = crate::game_loop::skills::abnormal::visual_effects(world, npc_oid);
    Some(bytes::Bytes::from(sp::fake_player_info(
        &v, t, fpc, clan, collision, &visuals,
    )))
}

pub(crate) fn store_message(world: &World, npc_oid: i32) -> Option<Vec<u8>> {
    let fpc = info(world, npc_oid)?;
    let message = fpc.private_store_message.as_str();
    if fpc.private_store_type <= 0 || message.is_empty() {
        return None;
    }
    match fpc.private_store_type {
        1 => Some(sp::msg_sell(npc_oid, message)),
        3 => Some(sp::msg_buy(npc_oid, message)),
        5 => Some(sp::recipe_shop_msg(npc_oid, message)),
        8 => Some(sp::ex_private_store_whole_msg(npc_oid, message)),
        _ => None,
    }
}
