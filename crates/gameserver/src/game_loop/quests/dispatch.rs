use super::QuestCtx;
use super::QuestScript;
use super::no_quest_html;
use super::send_no_quest_html;
use super::show_result;
use crate::game_loop::{helpers, npc};
use std::fmt::Write as _;

use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::components::player::{LastFolkNpc, LastQuestNpc};
use data::model::components::social::Quests;
use data::model::quest::state;
use network::enter_world as ew;
use network::server_packets;
use std::sync::Arc;
use tracing::warn;
pub(crate) fn quest_link(
    world: &mut World,
    client_id: u32,
    player: i32,
    npc_oid: i32,
    command: &str,
) {
    let rest = command.strip_prefix("Script").map_or("", str::trim);
    if rest.is_empty() {
        show_quest_window_all(world, client_id, player, npc_oid);
    } else if let Some((name, event)) = rest.split_once(' ') {
        process_page_event(world, client_id, player, npc_oid, name, event.trim());
    } else {
        show_quest_window(world, client_id, player, npc_oid, rest);
    }
}

fn show_quest_window_all(world: &mut World, client_id: u32, player: i32, npc_oid: i32) {
    let template_id = npc::npc_id_of(world, npc_oid).unwrap_or(0);
    let registry = world.quests.clone();
    for script in registry.talk_quests(template_id) {
        if script.id() > 0 || !script.bare_talk() {
            continue;
        }
        let html = {
            let mut ctx = QuestCtx::new(world, client_id, player, npc_oid, script.clone());
            script.on_talk(&mut ctx)
        };
        if let Some(html) = html {
            show_result(world, client_id, npc_oid, &script, Some(html));
            return;
        }
    }
    let candidates: Vec<_> = registry
        .talk_quests(template_id)
        .into_iter()
        .filter(|q| q.id() > 0 && q.id() < 20000 && q.id() != 255)
        .collect();
    let mut quests = Vec::with_capacity(candidates.len());
    for q in candidates {
        if !talk_shows_no_quest(world, client_id, player, npc_oid, &q) {
            quests.push(q);
        }
    }
    order_quest_list(&mut quests, world.cfg.general.order_quest_list_by_quest_id);
    match quests.len() {
        0 => send_no_quest_html(world, client_id, npc_oid),
        1 => show_quest_window(world, client_id, player, npc_oid, quests[0].name()),
        _ => show_quest_choose_window(world, client_id, player, npc_oid, &quests),
    }
}

/// Quests with nothing to say here are not listed: a completed one may have no
/// button string for its state and would show as a blank button. A script
/// returning `None` is kept.
pub(crate) fn talk_shows_no_quest(
    world: &mut World,
    client_id: u32,
    player: i32,
    npc_oid: i32,
    script: &Arc<dyn QuestScript>,
) -> bool {
    let res = {
        let mut ctx = QuestCtx::new_simulated(world, client_id, player, npc_oid, script.clone());
        script.on_talk(&mut ctx)
    };
    match res {
        Some(html) => html == no_quest_html(world, player),
        None => false,
    }
}

/// Sorted and de-duplicated by quest id.
pub(crate) fn order_quest_list(quests: &mut Vec<Arc<dyn QuestScript>>, enabled: bool) {
    if !enabled {
        return;
    }
    quests.sort_by_key(|q| q.id());
    quests.dedup_by_key(|q| q.id());
}

/// The `NpcString` block with the quest's name (`<id>01`/`02`/`03`: can start,
/// in progress, completed). Quests above 10000 keep their names 5000 lower.
pub(super) fn quest_name_npc_string_id(quest_id: i32) -> i32 {
    if quest_id > 10000 {
        quest_id - 5000
    } else {
        quest_id
    }
}

fn show_quest_choose_window(
    world: &mut World,
    client_id: u32,
    player: i32,
    npc_oid: i32,
    quests: &[Arc<dyn QuestScript>],
) {
    let template_id = npc::npc_id_of(world, npc_oid).unwrap_or(0);
    let registry = world.quests.clone();
    let mut started = String::new();
    let mut can_start = String::new();
    let mut unavailable = String::new();
    let mut completed = String::new();

    let mut start_count = 0;
    let mut start_quest: Option<&'static str> = None;
    for q in quests {
        let button = |sb: &mut String, color: &str, suffix: &str| {
            let _ = write!(
                sb,
                "<font color=\"{color}\"><button icon=\"quest\" align=\"left\" \
                 action=\"bypass npc_{npc_oid}_Script {}\"><fstring>{}{suffix}</fstring></button></font>",
                q.name(),
                q.npc_string_id()
            );
        };
        let now = commons::util::now_millis();
        let qstate = world
            .objects
            .get_component::<Quests>(&player)
            .and_then(|qs| qs.0.get(q.name()))
            .map(|qs| {
                (
                    qs.state,
                    qs.is_started(),
                    qs.state == state::COMPLETED && qs.is_now_available(now),
                )
            });
        match qstate {
            None | Some((state::CREATED, _, _) | (_, _, true)) => {
                if !registry.is_start_npc(q.name(), template_id) {
                    continue;
                }
                let created = !matches!(qstate, Some((_, _, true)));
                let gate = {
                    let mut ctx = QuestCtx::new(world, client_id, player, npc_oid, q.clone());
                    q.start_condition_html(&mut ctx)
                };
                // An empty start-condition page (a race or class gate) hides
                // the quest instead of listing it red.
                if created && gate.as_deref() == Some("") {
                    continue;
                }
                if gate.is_none() {
                    start_count += 1;
                    start_quest = Some(q.name());
                    button(&mut can_start, "bbaa88", "01");
                } else {
                    button(&mut unavailable, "a62f31", "01");
                }
            }
            _ if talk_shows_no_quest(world, client_id, player, npc_oid, q) => {}
            Some((_, true, _)) => {
                start_count += 1;
                start_quest = Some(q.name());
                button(&mut started, "ffdd66", "02");
            }
            Some((state::COMPLETED, _, _)) => button(&mut completed, "787878", "03"),
            _ => {}
        }
    }

    if start_count == 1 {
        show_quest_window(
            world,
            client_id,
            player,
            npc_oid,
            start_quest.expect("count == 1"),
        );
        return;
    }

    let content = if started.is_empty()
        && can_start.is_empty()
        && unavailable.is_empty()
        && completed.is_empty()
    {
        no_quest_html(world, world.player_oid(client_id).unwrap_or(0))
    } else {
        format!("<html><body>{started}{can_start}{unavailable}{completed}</body></html>")
    };
    let content = content.replace("%objectId%", &npc_oid.to_string());
    helpers::send_to_client(
        world,
        client_id,
        server_packets::npc_html_message(npc_oid, &content),
    );
    helpers::send_action_failed(world, client_id);
}

fn show_quest_window(
    world: &mut World,
    client_id: u32,
    player: i32,
    npc_oid: i32,
    quest_name: &str,
) {
    let registry = world.quests.clone();
    let Some(script) = registry.by_name(quest_name) else {
        send_no_quest_html(world, client_id, npc_oid);
        helpers::send_action_failed(world, client_id);
        return;
    };
    if script.id() >= 1 && script.id() < 20000 {
        let (overloaded, has_state) = {
            let ctx = QuestCtx::new(world, client_id, player, npc_oid, script.clone());
            (
                ctx.weight_penalty() >= 3 || !ctx.is_inventory_under(0.9, true),
                ctx.has_qs(),
            )
        };
        if overloaded {
            helpers::send_sm_bare_to_client(
                world,
                client_id,
                server_packets::sm_ids::UNABLE_TO_PROCESS_THIS_REQUEST_UNTIL_YOUR_INVENTORY_S_WEIGHT_AND_SLOT_COUNT_ARE_LESS_THAN_80_PERCENT_OF_CAPACITY,
            );
            return;
        }
        let active = world
            .objects
            .get_component::<Quests>(&player)
            .map_or(0, |quests| {
                quests
                    .0
                    .iter()
                    .filter(|(name, qs)| {
                        qs.is_started() && registry.quest_id(name).is_some_and(|id| id > 1)
                    })
                    .count()
            });
        if !has_state && active > 40 {
            if let Some(content) = crate::game_loop::helpers::read_htm_for(
                world,
                player,
                format!("{}data/html/fullquest.html", world.data.root),
            ) {
                helpers::send_to_client(
                    world,
                    client_id,
                    server_packets::npc_html_message(npc_oid, &content),
                );
            }
            return;
        }
    }
    world.objects.add_components(&player, LastQuestNpc(npc_oid));
    let template_id = npc::npc_id_of(world, npc_oid).unwrap_or(0);
    let res = {
        let mut ctx = QuestCtx::new(world, client_id, player, npc_oid, script.clone());
        let gate = if registry.is_start_npc(quest_name, template_id) && ctx.is_created() {
            script.start_condition_html(&mut ctx)
        } else {
            None
        };
        match gate {
            Some(html) => Some(html),
            None => script.on_talk(&mut ctx),
        }
    };
    show_result(world, client_id, npc_oid, &script, res);
    // `ActionFailed` last, or the client keeps waiting for another packet.
    helpers::send_action_failed(world, client_id);
}

pub(crate) fn process_script_event(
    world: &mut World,
    client_id: u32,
    player: i32,
    name: &str,
    event: &str,
) {
    process_page_event(world, client_id, player, 0, name, event);
}

/// Sends a page button's event to an NPC in range. It must be the script's own
/// NPC or the one whose page offered the button, a seasonal script answers only
/// while its event is on, and html or path events are dropped. `page_npc` is 0
/// for none.
pub(crate) fn process_page_event(
    world: &mut World,
    client_id: u32,
    player: i32,
    page_npc: i32,
    name: &str,
    event: &str,
) {
    if event.is_empty()
        || !is_plain_event(event)
        || world.quests.by_name(name).is_none()
        || is_event_over(world, name)
    {
        return;
    }
    let in_range = |world: &World, npc: i32| {
        world.objects.has_component::<data::model::npc::Npc>(&npc)
            && crate::game_loop::space::distance::within_2d(
                world,
                player,
                npc,
                crate::game_loop::combat::target::INTERACTION_DISTANCE,
            )
    };
    let folk = world
        .objects
        .get_component::<LastFolkNpc>(&player)
        .map(|&LastFolkNpc(npc)| npc);
    let quest_npc = world
        .objects
        .get_component::<LastQuestNpc>(&player)
        .map(|&LastQuestNpc(npc)| npc);
    let answers = |world: &World, oid: i32| {
        oid > 0
            && in_range(world, oid)
            && (oid == page_npc
                || npc::npc_id_of(world, oid)
                    .is_some_and(|npc_id| world.quests.speaks_through(name, npc_id)))
    };
    let Some(npc) = [folk, quest_npc, Some(page_npc)]
        .into_iter()
        .flatten()
        .find(|&oid| answers(world, oid))
    else {
        return;
    };
    process_quest_event(world, client_id, player, npc, name, event);
}

/// Rejects html and paths: many scripts answer with the event's own text as the
/// page to show.
fn is_plain_event(event: &str) -> bool {
    !event.contains(['<', '>', '/', '\\']) && !event.contains("..")
}

fn is_event_over(world: &World, script: &str) -> bool {
    crate::game_loop::events::long_time_event::EVENT_SCRIPTS.contains(&script)
        && !world.long_time_events.is_event_period(script)
}

fn tell(
    world: &mut World,
    scripts: Vec<Arc<dyn QuestScript>>,
    (client_id, player, npc): (u32, i32, i32),
    hook: impl Fn(&dyn QuestScript, &mut QuestCtx),
) {
    for script in scripts {
        let mut ctx = QuestCtx::new(world, client_id, player, npc, script.clone());
        hook(script.as_ref(), &mut ctx);
    }
}

fn tell_of_npc(
    world: &mut World,
    scripts: Vec<Arc<dyn QuestScript>>,
    npc: i32,
    hook: impl Fn(&dyn QuestScript, &mut QuestCtx),
) {
    tell(world, scripts, (0, 0, npc), hook);
}

/// `who` is the client, the player and the npc; 0 where there is none.
pub(crate) fn tell_everyone(
    world: &mut World,
    who: (u32, i32, i32),
    hook: impl Fn(&dyn QuestScript, &mut QuestCtx),
) {
    let scripts = world.quests.global_event_quests();
    tell(world, scripts, who, hook);
}

fn tell_player(
    world: &mut World,
    player: i32,
    npc: i32,
    hook: impl Fn(&dyn QuestScript, &mut QuestCtx),
) {
    if let Some(client_id) = helpers::client_for_player(world, player) {
        tell_everyone(world, (client_id, player, npc), hook);
    }
}

pub(crate) fn process_quest_event(
    world: &mut World,
    client_id: u32,
    player: i32,
    npc_oid: i32,
    name: &str,
    event: &str,
) {
    let registry = world.quests.clone();
    let Some(script) = registry.by_name(name) else {
        warn!("Quest event for unknown quest [{name}].");
        return;
    };
    let res = {
        let mut ctx = QuestCtx::new(world, client_id, player, npc_oid, script.clone());
        script.on_event(&mut ctx, event)
    };
    show_result(world, client_id, npc_oid, &script, res);
}

pub(crate) fn notify_first_talk(
    world: &mut World,
    client_id: u32,
    player: i32,
    npc_oid: i32,
    template_id: i32,
) -> bool {
    let registry = world.quests.clone();
    let scripts = registry.first_talk_quests(template_id);
    if scripts.is_empty() {
        return false;
    }
    for script in scripts {
        let res = {
            let mut ctx = QuestCtx::new(world, client_id, player, npc_oid, script.clone());
            script.on_first_talk(&mut ctx)
        };
        show_result(world, client_id, npc_oid, &script, res);
    }
    true
}

pub(crate) fn notify_aggro_range_enter(
    world: &mut World,
    npc_oid: i32,
    template_id: i32,
    player_oid: i32,
) {
    let registry = world.quests.clone();
    let scripts = registry.aggro_enter_quests(template_id);
    if scripts.is_empty() {
        return;
    }
    let Some(client_id) = helpers::client_for_player(world, player_oid) else {
        return;
    };
    for script in scripts {
        let mut ctx = QuestCtx::new(world, client_id, player_oid, npc_oid, script.clone());
        script.on_aggro_range_enter(&mut ctx);
    }
}

pub(crate) fn notify_npc_hate(
    world: &mut World,
    npc_oid: i32,
    template_id: i32,
    player_oid: i32,
) -> bool {
    let registry = world.quests.clone();
    let scripts = registry.npc_hate_quests(template_id);
    if scripts.is_empty() {
        return true;
    }
    let Some(client_id) = helpers::client_for_player(world, player_oid) else {
        return true;
    };
    scripts.into_iter().all(|script| {
        let mut ctx = QuestCtx::new(world, client_id, player_oid, npc_oid, script.clone());
        script.on_npc_hate(&mut ctx)
    })
}

pub(crate) fn notify_summon_spawn(world: &mut World, owner_oid: i32, summon_oid: i32, npc_id: i32) {
    let registry = world.quests.clone();
    let scripts = registry.summon_spawn_quests(npc_id);
    if scripts.is_empty() {
        return;
    }
    let client_id = helpers::client_for_player(world, owner_oid).unwrap_or(0);
    for script in scripts {
        let mut ctx = QuestCtx::new(world, client_id, owner_oid, summon_oid, script.clone());
        script.on_summon_spawn(&mut ctx);
    }
}

/// The in-context player is the cast's target when that is a player.
pub(crate) fn notify_spell_finished(
    world: &mut World,
    npc_oid: i32,
    template_id: i32,
    skill_id: i32,
    target_oid: i32,
) {
    let registry = world.quests.clone();
    let scripts = registry.spell_finished_quests(template_id);
    if scripts.is_empty() {
        return;
    }
    let is_player_target = world
        .objects
        .get_component::<data::model::Player>(&target_oid)
        .is_some();
    let (player, client_id) = if is_player_target {
        match helpers::client_for_player(world, target_oid) {
            Some(c) => (target_oid, c),
            None => (target_oid, 0),
        }
    } else {
        (0, 0)
    };
    for script in scripts {
        let mut ctx = QuestCtx::new(world, client_id, player, npc_oid, script.clone());
        script.on_spell_finished(&mut ctx, skill_id);
    }
}

pub(crate) fn notify_kill(
    world: &mut World,
    killer_oid: i32,
    npc_oid: i32,
    template_id: i32,
    is_summon: bool,
) {
    let registry = world.quests.clone();
    let scripts = registry.kill_quests(template_id);
    if scripts.is_empty() {
        return;
    }
    let Some(client_id) = helpers::client_for_player(world, killer_oid) else {
        return;
    };
    for script in scripts {
        let mut ctx = QuestCtx::new(world, client_id, killer_oid, npc_oid, script.clone());
        ctx.attack_is_summon = is_summon;
        script.on_kill(&mut ctx);
        // A fresh context: `on_kill` may have retargeted its own at a party
        // member.
        let mut ctx = QuestCtx::new(world, client_id, killer_oid, npc_oid, script.clone());
        if ctx.has_qs() {
            let log = script.npc_log_list(&mut ctx);
            if !log.is_empty() {
                ctx.send(server_packets::ex_quest_npc_log_list(script.id(), &log));
            }
        }
    }
}

pub(crate) fn notify_attack(
    world: &mut World,
    player_oid: i32,
    npc_oid: i32,
    template_id: i32,
    skill_id: Option<i32>,
    is_summon: bool,
    damage: f64,
) {
    let registry = world.quests.clone();
    let scripts = registry.attack_quests(template_id);
    if scripts.is_empty() {
        return;
    }
    let Some(client_id) = helpers::client_for_player(world, player_oid) else {
        return;
    };
    for script in scripts {
        let mut ctx = QuestCtx::new(world, client_id, player_oid, npc_oid, script.clone());
        ctx.attack_skill_id = skill_id;
        ctx.attack_is_summon = is_summon;
        ctx.attack_damage = damage;
        script.on_attack(&mut ctx);
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn notify_skill_see(
    world: &mut World,
    caster_oid: i32,
    npc_oid: i32,
    template_id: i32,
    skill_id: i32,
    skill_level: i32,
    targets: &[i32],
    is_summon: bool,
) {
    let registry = world.quests.clone();
    let scripts = registry.skill_see_quests(template_id);
    if scripts.is_empty() {
        return;
    }
    let Some(client_id) = helpers::client_for_player(world, caster_oid) else {
        return;
    };
    for script in scripts {
        let mut ctx = QuestCtx::new(world, client_id, caster_oid, npc_oid, script.clone());
        ctx.attack_is_summon = is_summon;
        script.on_skill_see(&mut ctx, skill_id, skill_level, targets);
    }
}

pub(crate) fn notify_olympiad_match_result(world: &mut World, player: i32, won: Option<bool>) {
    let Some(client_id) = helpers::client_for_player(world, player) else {
        return;
    };
    let scripts = world.quests.olympiad_result_quests();
    tell(world, scripts, (client_id, player, 0), |script, ctx| {
        script.on_olympiad_match_result(ctx, won);
    });
}

pub(crate) fn notify_ceremony_match_result(world: &mut World, player: i32) {
    let Some(client_id) = helpers::client_for_player(world, player) else {
        return;
    };
    let scripts = world.quests.ceremony_result_quests();
    tell(world, scripts, (client_id, player, 0), |script, ctx| {
        script.on_ceremony_match_result(ctx);
    });
}

pub(crate) fn notify_login(world: &mut World, client_id: u32, player: i32) {
    tell_everyone(world, (client_id, player, 0), |script, ctx| {
        script.on_login(ctx);
    });
}

pub(crate) fn notify_tutorial_mark(world: &mut World, client_id: u32, player: i32, mark_id: i32) {
    tell_everyone(world, (client_id, player, 0), |s, ctx| {
        s.on_tutorial_mark(ctx, mark_id);
    });
}

#[derive(Clone, Copy)]
pub(crate) enum ItemEvent {
    PickedUp,
    Improved,
}

pub(crate) fn notify_item_event(
    world: &mut World,
    client_id: u32,
    player: i32,
    item_id: i32,
    event: ItemEvent,
) {
    tell_everyone(world, (client_id, player, 0), |s, ctx| match event {
        ItemEvent::PickedUp => s.on_item_pickup(ctx, item_id),
        ItemEvent::Improved => s.on_item_improved(ctx, item_id),
    });
}

pub(crate) fn notify_item_create(world: &mut World, client_id: u32, player: i32, item_id: i32) {
    let scripts = world.quests.item_create_quests(item_id);
    tell(world, scripts, (client_id, player, 0), |script, ctx| {
        script.on_item_create(ctx, item_id);
    });
}

/// Run after the code that gave the item has finished; a player gone by then is
/// skipped.
pub(crate) fn drain_item_events(world: &mut World) {
    if world.pending_item_events.is_empty() {
        return;
    }
    let events = std::mem::take(&mut world.pending_item_events);
    let registry = world.quests.clone();
    for (player, item_id, created) in events {
        let Some(client_id) = helpers::client_for_player(world, player) else {
            continue;
        };
        if created {
            notify_item_create(world, client_id, player, item_id);
        }
        for script in registry.item_add_quests(item_id) {
            let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
            script.on_item_add(&mut ctx, item_id);
        }
    }
}

pub(crate) fn notify_fishing(world: &mut World, player: i32, win: bool) {
    tell_player(world, player, 0, |script, ctx| script.on_fishing(ctx, win));
}

pub(crate) fn notify_monster_kill(world: &mut World, killer: i32, npc: i32) {
    tell_player(world, killer, npc, |s, ctx| s.on_monster_kill(ctx));
}

pub(crate) fn notify_agathion(world: &mut World, player: i32, agathion_id: i32, summoned: bool) {
    tell_player(world, player, 0, |script, ctx| {
        script.on_agathion(ctx, agathion_id, summoned);
    });
}

pub(crate) fn notify_world_chat(world: &mut World, player: i32) {
    tell_player(world, player, 0, |script, ctx| script.on_world_chat(ctx));
}

pub(crate) fn notify_social_action(world: &mut World, player: i32, action_id: i32) {
    tell_player(world, player, 0, |s, ctx| {
        s.on_social_action(ctx, action_id);
    });
}

pub(crate) fn notify_ability_points_changed(world: &mut World, player: i32) {
    tell_player(world, player, 0, |s, ctx| s.on_ability_points_changed(ctx));
}

pub(crate) fn notify_castle_siege_finish(world: &mut World, player: i32) {
    tell_player(world, player, 0, |s, ctx| s.on_castle_siege_finish(ctx));
}

pub(crate) fn notify_item_talk(world: &mut World, client_id: u32, player: i32, item_id: i32) {
    let registry = world.quests.clone();
    for script in registry.item_talk_quests(item_id) {
        let res = {
            let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
            script.on_item_talk(&mut ctx, item_id)
        };
        show_result(world, client_id, 0, &script, res);
    }
}

/// The press must be one the open tutorial page offered, and it charges the
/// `ServerBypass` flood slot. `tutorial_close` needs no page.
pub(crate) fn handle_tutorial_bypass(
    world: &mut World,
    client_id: u32,
    bypass: &str,
    fire_bypass_event: bool,
) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if bypass != "tutorial_close"
        && !crate::game_loop::client::bypass::tutorial_page_offers(world, client_id, bypass)
    {
        return;
    }
    if !crate::game_loop::client::flood::gate(
        world,
        client_id,
        data::config::flood_protector::FloodAction::ServerBypass,
    ) {
        return;
    }
    if bypass.starts_with("admin_") {
        crate::game_loop::admin::use_admin_command(world, client_id, bypass, true);
    } else {
        crate::game_loop::client::bypass::run_targetless_handler(world, client_id, player, bypass);
    }
    if fire_bypass_event {
        tell_everyone(world, (client_id, player, 0), |script, ctx| {
            script.on_player_bypass(ctx, bypass);
        });
    }
}

pub(crate) fn forget_seen_creature(world: &mut World, creature: i32) {
    world
        .objects
        .for_each_mut::<&mut data::model::components::space::SeenCreatures>(|mut seen| {
            seen.0.remove(&creature);
        });
}

/// Sight range is the template's aggro range, or `AltPartyRange` without one. A
/// creature that leaves the watched region block is forgotten and seen anew
/// when it returns.
pub(crate) fn handle_creature_see_sweep(world: &mut World) {
    use crate::game_loop::helpers::is_teleporting;
    let registry = world.quests.clone();
    let mut watchers: Vec<(
        i32,
        i32,
        data::model::region::RegionKey,
        data::model::components::space::Position,
    )> = Vec::new();
    world.objects.for_each_mut::<(
        &data::model::npc::Npc,
        &data::model::components::space::Position,
        &data::model::components::stats::Vitals,
        &data::model::components::space::RegionCell,
    )>(|(n, p, v, r)| {
        if !v.dead && registry.has_creature_see(n.npc_id) {
            watchers.push((n.object_id, n.npc_id, r.0, *p));
        }
    });
    let always_on = world.cfg.general.grids_always_on;
    for (npc_oid, npc_id, region, pos) in watchers {
        if !always_on && !crate::game_loop::npc::ai::region_active(world, npc_oid) {
            continue;
        }
        let range = {
            let aggro = world.data.npc_data.get(npc_id).map_or(0, |t| t.aggro_range);
            f64::from(if aggro > 0 {
                aggro
            } else {
                world.cfg.character.alt_party_range
            })
        };
        let instance = crate::game_loop::helpers::instance_of(world, npc_oid);
        let in_sight = |world: &World, oid: i32| {
            if crate::game_loop::helpers::instance_of(world, oid) != instance {
                return false;
            }
            if helpers::is_dead(world, oid) {
                return false;
            }
            crate::game_loop::space::distance::within_3d_xyz(world, oid, pos.x, pos.y, pos.z, range)
        };
        let mut fresh: Vec<i32> = Vec::new();
        for pid in world.players_visible_from(region).collect::<Vec<_>>() {
            let hidden = world
                .objects
                .get_component::<data::model::components::player::AdminFlags>(&pid)
                .is_some_and(|f| f.hidden);
            if !hidden && !is_teleporting(world, pid) && in_sight(world, pid) {
                fresh.push(pid);
            }
        }
        for noid in world.npcs_visible_from(region) {
            if noid != npc_oid && in_sight(world, noid) {
                fresh.push(noid);
            }
        }
        if world
            .objects
            .get_component::<data::model::components::space::SeenCreatures>(&npc_oid)
            .is_none()
        {
            world.objects.add_components(
                &npc_oid,
                data::model::components::space::SeenCreatures::default(),
            );
        }
        let gone: Vec<i32> = world
            .objects
            .get_component::<data::model::components::space::SeenCreatures>(&npc_oid)
            .map(|seen| seen.0.iter().copied())
            .into_iter()
            .flatten()
            .filter(|&c| {
                crate::game_loop::helpers::instance_of(world, c) != instance
                    || crate::game_loop::space::position::region_cell_of(world, c).is_none_or(
                        |cell| (cell.0 - region.0).abs() > 1 || (cell.1 - region.1).abs() > 1,
                    )
            })
            .collect();
        let newly: Vec<i32> = {
            let Some(seen) = world
                .objects
                .get_component_mut::<data::model::components::space::SeenCreatures>(&npc_oid)
            else {
                continue;
            };
            seen.0.retain(|c| !gone.contains(c));
            fresh.into_iter().filter(|&c| seen.0.insert(c)).collect()
        };
        for creature in newly {
            let is_player = world
                .objects
                .has_component::<data::model::Player>(&creature);
            let (player, client_id) = if is_player {
                (
                    creature,
                    helpers::client_for_player(world, creature).unwrap_or(0),
                )
            } else {
                (0, 0)
            };
            for script in registry.creature_see_quests(npc_id) {
                let mut ctx = QuestCtx::new(world, client_id, player, npc_oid, script.clone());
                script.on_creature_see(&mut ctx, creature);
            }
        }
    }
    world
        .scheduler
        .schedule(world.tick + 10, ScheduledTask::CreatureSeeSweep);
}

pub(crate) fn notify_spawn(world: &mut World, npc_oid: i32, template_id: i32) {
    let registry = world.quests.clone();
    let scripts = registry.spawn_quests(template_id);
    for script in scripts {
        let mut ctx = QuestCtx::new(world, 0, 0, npc_oid, script.clone());
        script.on_spawn(&mut ctx);
    }
}

pub(crate) fn notify_trap_triggered(world: &mut World, trap_oid: i32) {
    let Some(npc_id) = crate::game_loop::npc::npc_id_of(world, trap_oid) else {
        return;
    };
    let scripts = world.quests.trap_quests(npc_id);
    tell_of_npc(world, scripts, trap_oid, |s, ctx| s.on_trap_triggered(ctx));
}

/// What a walking NPC has come to the end of.
#[derive(Clone, Copy)]
pub(crate) enum Arrival {
    Move,
    RouteNode,
    Route,
}

pub(crate) fn notify_arrival(world: &mut World, npc_oid: i32, template_id: i32, arrival: Arrival) {
    let scripts = match arrival {
        Arrival::Move => world.quests.move_finished_quests(template_id),
        Arrival::RouteNode => world.quests.node_arrived_quests(template_id),
        Arrival::Route => world.quests.route_finished_quests(template_id),
    };
    tell_of_npc(world, scripts, npc_oid, |s, ctx| match arrival {
        Arrival::Move => s.on_move_finished(ctx),
        Arrival::RouteNode => s.on_node_arrived(ctx),
        Arrival::Route => s.on_route_finished(ctx),
    });
}

pub(crate) fn notify_menu_select(
    world: &mut World,
    client_id: u32,
    player_oid: i32,
    npc_oid: i32,
    command: &str,
) {
    let Some(template_id) = world
        .objects
        .get_component::<data::model::npc::Npc>(&npc_oid)
        .map(|n| n.npc_id)
    else {
        return;
    };
    let registry = world.quests.clone();
    let scripts = registry.menu_select_quests(template_id);
    if scripts.is_empty() {
        return;
    }
    let Some((ask, reply)) = parse_menu_select(command) else {
        return;
    };
    for script in scripts {
        if is_event_over(world, script.name()) {
            continue;
        }
        let mut ctx = QuestCtx::new(world, client_id, player_oid, npc_oid, script.clone());
        script.on_menu_select(&mut ctx, ask, reply);
    }
}

fn parse_menu_select(command: &str) -> Option<(i32, i32)> {
    let query = &command[command.find('?')? + 1..];
    let mut parts = query.split('&');
    let value = |p: Option<&str>| p?.split('=').nth(1)?.trim().parse::<i32>().ok();
    let ask = value(parts.next())?;
    let reply = value(parts.next())?;
    Some((ask, reply))
}

fn ctx_player_of(world: &World, creature: i32) -> (i32, u32) {
    match helpers::client_for_player(world, creature) {
        Some(client_id) => (creature, client_id),
        None if world
            .objects
            .has_component::<data::model::Player>(&creature) =>
        {
            (creature, 0)
        }
        None => (0, 0),
    }
}

pub(crate) fn notify_enter_zone(world: &mut World, creature: i32, zone_id: i32) {
    notify_zone(world, creature, zone_id, true);
}

pub(crate) fn notify_exit_zone(world: &mut World, creature: i32, zone_id: i32) {
    notify_zone(world, creature, zone_id, false);
}

fn notify_zone(world: &mut World, creature: i32, zone_id: i32, enter: bool) {
    let registry = world.quests.clone();
    let (player, client_id) = ctx_player_of(world, creature);
    let npc = world
        .objects
        .has_component::<data::model::npc::Npc>(&creature);
    let scripts = if enter {
        registry.enter_zone_quests(zone_id)
    } else {
        registry.exit_zone_quests(zone_id)
    };
    for script in scripts {
        if npc && !script.zone_hears_npcs() {
            continue;
        }
        let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
        if enter {
            script.on_enter_zone(&mut ctx, creature, zone_id);
        } else {
            script.on_exit_zone(&mut ctx, creature, zone_id);
        }
    }
}

/// The first script answering a `DamageReturn` sets the damage.
pub(crate) fn notify_damage_received(
    world: &mut World,
    npc_oid: i32,
    attacker: i32,
    damage: f64,
    skill: bool,
) -> Option<super::DamageReturn> {
    let template_id = crate::game_loop::npc::npc_id_of(world, npc_oid)?;
    let registry = world.quests.clone();
    let scripts = registry.damage_received_quests(template_id);
    if scripts.is_empty() {
        return None;
    }
    let (player, client_id) = ctx_player_of(world, attacker);
    let mut out = None;
    for script in scripts {
        let mut ctx = QuestCtx::new(world, client_id, player, npc_oid, script.clone());
        let r = script.on_damage_received(&mut ctx, attacker, damage, skill);
        out = out.or(r);
    }
    out
}

pub(crate) fn notify_instance_enter(
    world: &mut World,
    player: i32,
    instance_id: i32,
    first_enter: bool,
) {
    let Some(template_id) = world.instances.get(instance_id).map(|i| i.template_id) else {
        return;
    };
    let registry = world.quests.clone();
    let (player, client_id) = ctx_player_of(world, player);
    for script in registry.instance_enter_quests(template_id) {
        let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
        script.on_instance_enter(&mut ctx, instance_id, first_enter);
    }
}

pub(crate) fn notify_instance_leave(
    world: &mut World,
    player: i32,
    instance_id: i32,
    template_id: i32,
) {
    let registry = world.quests.clone();
    let (player, client_id) = ctx_player_of(world, player);
    for script in registry.instance_enter_quests(template_id) {
        let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
        script.on_instance_leave(&mut ctx, instance_id);
    }
}

pub(crate) fn show_instance_html(
    world: &mut World,
    player: i32,
    npc: i32,
    template_id: i32,
    html: &str,
) {
    let scripts = world.quests.instance_enter_quests(template_id);
    let (Some(script), Some(client_id)) = (
        scripts.into_iter().next(),
        helpers::client_for_player(world, player),
    ) else {
        return;
    };
    QuestCtx::new(world, client_id, player, npc, script).show_html_file(html);
}

pub(crate) fn notify_creature_death(
    world: &mut World,
    npc_oid: i32,
    template_id: i32,
    killer: i32,
) {
    let registry = world.quests.clone();
    let scripts = registry.creature_death_quests(template_id);
    if scripts.is_empty() {
        return;
    }
    let (player, client_id) = ctx_player_of(world, killer);
    for script in scripts {
        let mut ctx = QuestCtx::new(world, client_id, player, npc_oid, script.clone());
        script.on_creature_death(&mut ctx, killer);
    }
}

pub(crate) fn notify_level_changed(world: &mut World, player: i32, old_level: i32, new_level: i32) {
    let client_id = helpers::client_for_player(world, player).unwrap_or(0);
    tell_everyone(world, (client_id, player, 0), |script, ctx| {
        script.on_level_changed(ctx, old_level, new_level);
    });
}

pub(crate) fn handle_request_call_to_change_class(world: &mut World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if helpers::is_dead(world, player) || helpers::level_of(world, player).unwrap_or(0) < 85 {
        return;
    }
    let registry = world.quests.clone();
    for script in registry.global_event_quests() {
        let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
        if ctx.is_in_party() || !ctx.is_in_category("FOURTH_CLASS_GROUP") {
            return;
        }
        script.on_call_to_change_class(&mut ctx);
    }
}

pub(crate) fn handle_request_change_to_awakened_class(
    world: &mut World,
    client_id: u32,
    body: &[u8],
) {
    let Some((player, change)) = helpers::player_and_fields::<i32>(world, client_id, body) else {
        return;
    };
    if change != 1 {
        helpers::send_action_failed(world, client_id);
        return;
    }
    tell_everyone(world, (client_id, player, 0), |script, ctx| {
        script.on_change_to_awakened_class(ctx);
    });
}

pub(crate) fn handle_quest_timer(
    world: &mut World,
    quest: &'static str,
    name: &str,
    player: i32,
    npc: i32,
    seq: u64,
    period: Option<u64>,
) {
    if !super::timers::take_due_quest_timer(world, (quest, name, npc, player), seq, period) {
        return;
    }
    let client_id = if player == 0 {
        0
    } else {
        let Some(client_id) = helpers::client_for_player(world, player) else {
            return;
        };
        client_id
    };
    let registry = world.quests.clone();
    let Some(script) = registry.by_name(quest) else {
        return;
    };
    let mut ctx = QuestCtx::new(world, client_id, player, npc, script.clone());
    script.on_timer(&mut ctx, name);
}

pub(crate) fn handle_request_quest_list(world: &World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(quests) = world.objects.get_component::<Quests>(&player) else {
        return;
    };
    let pkt = ew::quest_list(quests, |name| world.quests.quest_id(name));
    helpers::send_to_client(world, client_id, pkt);
}

pub(crate) fn handle_request_quest_abort(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, [quest_id])) = helpers::player_and_ints(world, client_id, body) else {
        return;
    };
    on_quest_in_journal(world, (client_id, player), quest_id, |script, ctx| {
        ctx.exit_quest_type(super::QuestType::Repeatable, false);
        ctx.send_quest_list();
        script.on_quest_aborted(ctx);
    });
}

pub(crate) fn send_npc_log_list(world: &mut World, client_id: u32, player: i32, quest_id: i32) {
    on_quest_in_journal(world, (client_id, player), quest_id, |script, ctx| {
        let log = script.npc_log_list(ctx);
        ctx.send(server_packets::ex_quest_npc_log_list(script.id(), &log));
    });
}

fn on_quest_in_journal(
    world: &mut World,
    (client_id, player): (u32, i32),
    quest_id: i32,
    action: impl FnOnce(&dyn QuestScript, &mut QuestCtx),
) {
    let registry = world.quests.clone();
    let Some(script) = registry.by_id(quest_id) else {
        return;
    };
    let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
    if ctx.has_qs() {
        action(script.as_ref(), &mut ctx);
    }
}
