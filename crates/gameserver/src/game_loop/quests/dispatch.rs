//! Entry points: the `ScriptLink` bypass router, the `notify_*` event hooks,
//! the creature-see sweep, quest timers and the list/abort packets.

use super::QuestCtx;
use super::QuestScript;
use super::no_quest_html;
use super::send_no_quest_html;
use super::show_result;
use crate::game_loop::{helpers, npc};

use crate::model::components::player::{LastFolkNpc, LastQuestNpc};
use crate::model::components::social::QuestTimerSeqs;
use crate::model::components::social::Quests;
use crate::model::quest::state;
use crate::network::enter_world as ew;
use crate::network::server_packets;
use crate::scheduler::ScheduledTask;
use crate::world::World;
use std::sync::Arc;
use tracing::warn;
/// The `ScriptLink` bypass handler: `Script` (chooser), `Script <Name>`
/// (talk), `Script <Name> <event>` (html-button event, through
/// [`process_script_event`], which picks its own NPC). `command` is the full
/// bypass command starting with `Script`; `npc_oid` is the bypass target.
pub(crate) fn quest_link(
    world: &mut World,
    client_id: u32,
    player: i32,
    npc_oid: i32,
    command: &str,
) {
    let rest = command
        .strip_prefix("Script")
        .map(|r| r.trim())
        .unwrap_or("");
    if rest.is_empty() {
        show_quest_window_all(world, client_id, player, npc_oid);
    } else if let Some((name, event)) = rest.split_once(' ') {
        process_script_event(world, client_id, player, name, event.trim());
    } else {
        show_quest_window(world, client_id, player, npc_oid, rest);
    }
}

/// `QuestLink.showQuestWindow(player, npc)`: gather the NPC's talk quests →
/// chooser when several, straight to the single one, `noquest.htm` when
/// none. Quests whose simulated `onTalk` would only show the no-quest
/// message are dropped first, exactly as Java does — see
/// [`talk_shows_no_quest`].
fn show_quest_window_all(world: &mut World, client_id: u32, player: i32, npc_oid: i32) {
    let npc_id = npc::npc_id_of(world, npc_oid).unwrap_or(0);
    let registry = world.quests.clone();
    // Opted-in utility scripts (`bare_talk`, e.g. TeleportWithCharm) run
    // their `on_talk` from the bare quest-window route; a returned html
    // ends the interaction (see the trait method's deviation note).
    for script in registry.talk_quests(npc_id) {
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
        .talk_quests(npc_id)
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

/// Java's `Quest.getNoQuestMsg(player).equals(quest.onTalk(npc, player,
/// true))` probe: run the script's talk handler on a [simulated] context and
/// report whether all it would produce is `noquest.htm`. Both quest-window
/// routes drop such quests — a quest that has nothing to say at this NPC is
/// not listed at all.
///
/// This is not cosmetic. The chooser labels its buttons with the client
/// strings `<questId>01/02/03`, and a one-time quest may ship only `01` and
/// `02` ("… (In Progress)"). Interlude's Q404 had no `40403` for the
/// completed state, so listing it finished at Parina rendered a *blank*
/// grey button that answered
/// `noquest.htm` when clicked. Java never reaches that button because this
/// filter removes the quest first.
///
/// A script returning `None` is kept, matching Java: `equals(null)` is false.
///
/// [simulated]: QuestCtx::new_simulated
fn talk_shows_no_quest(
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

/// `Config.ORDER_QUEST_LIST_BY_QUESTID` (**True** here).
///
/// Java builds a `TreeMap<Integer, Quest>` keyed by id and takes its
/// `values()`, so the list comes out sorted **and de-duplicated by id** — two
/// scripts sharing an id collapse to one entry. The dedup is not incidental to
/// the ordering: it is what a map keyed by id does, and a sort alone would keep
/// both.
///
/// A named function rather than four lines inline so a test can drive the real
/// ordering with real scripts; the first version of that test sorted a local
/// `Vec<i32>` and proved nothing about this code at all.
pub(crate) fn order_quest_list(quests: &mut Vec<Arc<dyn QuestScript>>, enabled: bool) {
    if !enabled {
        return;
    }
    quests.sort_by_key(|q| q.id());
    quests.dedup_by_key(|q| q.id());
}

/// `QuestLink.showQuestChooseWindow`: one `<button>` per quest, colored and
/// labeled by state (`<fstring>{questId}01/02/03</fstring>` — client-side
/// strings). A single *available* quest short-circuits straight to it.
/// With `MultiLangEnable` a label the player's language localises (that npc
/// string, `en` included) is written out instead, formatted with an empty
/// list as its one argument, so `$s1` reads `[]`.
fn show_quest_choose_window(
    world: &mut World,
    client_id: u32,
    player: i32,
    npc_oid: i32,
    quests: &[Arc<dyn QuestScript>],
) {
    let npc_id = npc::npc_id_of(world, npc_oid).unwrap_or(0);
    let registry = world.quests.clone();
    let mut started = String::new();
    let mut can_start = String::new();
    let mut cant_start = String::new();
    let mut completed = String::new();

    let mut start_count = 0;
    let mut start_quest: Option<&'static str> = None;
    let lang = world
        .objects
        .get_component::<crate::model::Player>(&player)
        .and_then(|p| p.lang.clone())
        .filter(|_| world.cfg.multilingual.enable);
    let localisations = world.localisations.clone();
    for q in quests {
        let button = |sb: &mut String, color: &str, suffix: &str| {
            let localised = lang.as_deref().and_then(|lang| {
                let id = format!("{}{suffix}", q.id()).parse::<i32>().ok()?;
                Some(
                    localisations
                        .npc_string(lang, id)?
                        .format(&["[]".to_string()]),
                )
            });
            let label =
                localised.unwrap_or_else(|| format!("<fstring>{}{suffix}</fstring>", q.id()));
            sb.push_str(&format!(
                "<font color=\"{color}\"><button icon=\"quest\" align=\"left\" \
                 action=\"bypass npc_{npc_oid}_Script {}\">{label}</button></font>",
                q.name(),
            ));
        };
        let qstate = world
            .objects
            .get_component::<Quests>(&player)
            .and_then(|qs| qs.0.get(q.name()))
            .map(|qs| (qs.state, qs.is_started()));
        match qstate {
            None | Some((state::CREATED, _)) => {
                if !registry.is_start_npc(q.name(), npc_id) {
                    continue;
                }
                let eligible = {
                    let mut ctx = QuestCtx::new(world, client_id, player, npc_oid, q.clone());
                    q.start_condition_html(&mut ctx).is_none()
                };
                if eligible {
                    start_count += 1;
                    start_quest = Some(q.name());
                    button(&mut can_start, "bbaa88", "01");
                } else {
                    button(&mut cant_start, "a62f31", "01");
                }
            }
            // Java's `else if (getNoQuestMsg(player).equals(quest.onTalk(npc,
            // player, true))) continue;` sits ahead of both remaining arms: a
            // quest with nothing to say at this NPC gets no button at all.
            _ if talk_shows_no_quest(world, client_id, player, npc_oid, q) => continue,
            Some((_, true)) => {
                start_count += 1;
                start_quest = Some(q.name());
                button(&mut started, "ffdd66", "02");
            }
            Some((state::COMPLETED, _)) => button(&mut completed, "787878", "03"),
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
        && cant_start.is_empty()
        && completed.is_empty()
    {
        no_quest_html(world, world.player_oid(client_id).unwrap_or(0))
    } else {
        format!("<html><body>{started}{can_start}{cant_start}{completed}</body></html>")
    };
    let content = content.replace("%objectId%", &npc_oid.to_string());
    helpers::send_to_client(
        world,
        client_id,
        server_packets::npc_html_message(npc_oid, &content),
    );
    helpers::send_action_failed(world, client_id);
}

/// `QuestLink.showQuestWindow(player, npc, questId)` → `Quest.notifyTalk`:
/// the start-condition gate (only when this NPC starts the quest), else
/// `on_talk`. (The weight-penalty / 40-quest guards are unported — no
/// weight model.)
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
    world.objects.add_components(&player, LastQuestNpc(npc_oid));
    let npc_id = npc::npc_id_of(world, npc_oid).unwrap_or(0);
    let res = {
        let mut ctx = QuestCtx::new(world, client_id, player, npc_oid, script.clone());
        let gate = if registry.is_start_npc(quest_name, npc_id) && ctx.is_created() {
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
}

/// `Player.processScriptEvent`: the event goes to the last folk NPC when it
/// is within 2D interaction distance, else to the last quest-talk NPC under
/// the same range check, else nowhere. The bypass's own NPC plays no part.
pub(crate) fn process_script_event(
    world: &mut World,
    client_id: u32,
    player: i32,
    name: &str,
    event: &str,
) {
    if event.is_empty() || world.quests.by_name(name).is_none() {
        return;
    }
    let in_range = |world: &World, npc: i32| {
        world.objects.has_component::<crate::model::npc::Npc>(&npc)
            && crate::geo::distance::within_2d(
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
    let npc = match (folk, quest_npc) {
        (Some(npc), _) if in_range(world, npc) => npc,
        (_, Some(npc)) if npc > 0 && in_range(world, npc) => npc,
        _ => return,
    };
    process_quest_event(world, client_id, player, npc, name, event);
}

/// `Quest.notifyEvent` → `onEvent`.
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

/// `ON_PLAYER_BYPASS`: every global-events script sees the raw
/// `RequestBypassToServer` command before it is routed.
pub(crate) fn notify_player_bypass(world: &mut World, client_id: u32, player: i32, command: &str) {
    let registry = world.quests.clone();
    for script in registry.global_event_quests() {
        let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
        script.on_player_bypass(&mut ctx, command);
    }
}

/// `NpcAction`'s first-talk branch: if a script owns this NPC's chat
/// window, run its `onFirstTalk` and report `true` so the caller skips
/// `Npc.showChatWindow` entirely.
pub(crate) fn notify_first_talk(
    world: &mut World,
    client_id: u32,
    player: i32,
    npc_oid: i32,
    npc_id: i32,
) -> bool {
    let registry = world.quests.clone();
    let scripts = registry.first_talk_quests(npc_id);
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

/// `onAggroRangeEnter`: the aggro scan just seeded first hate on a player
/// inside a registered monster's range.
pub(crate) fn notify_aggro_range_enter(
    world: &mut World,
    npc_oid: i32,
    npc_id: i32,
    player_oid: i32,
) {
    let registry = world.quests.clone();
    let scripts = registry.aggro_enter_quests(npc_id);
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

/// `onSpellFinished`: a registered NPC's cast completed. The in-context
/// player is the cast's target when that target is a player (Java passes it
/// along); handlers that only touch the NPC work either way.
pub(crate) fn notify_spell_finished(
    world: &mut World,
    npc_oid: i32,
    npc_id: i32,
    skill_id: i32,
    target_oid: i32,
) {
    let registry = world.quests.clone();
    let scripts = registry.spell_finished_quests(npc_id);
    if scripts.is_empty() {
        return;
    }
    let is_player_target = world
        .objects
        .get_component::<crate::model::Player>(&target_oid)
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

/// `Attackable` kill → registered kill quests' `onKill`. Called from
/// `death::npc_do_die` after combat rewards; killer-only (the
/// `getRandomPartyMemberState` party sharing is a documented deviation).
pub(crate) fn notify_kill(
    world: &mut World,
    killer_oid: i32,
    npc_oid: i32,
    npc_id: i32,
    is_summon: bool,
) {
    crate::scripts::phantom_mask_effect::on_kill(world, killer_oid, npc_oid, is_summon);
    let registry = world.quests.clone();
    let scripts = registry.kill_quests(npc_id);
    if scripts.is_empty() {
        return;
    }
    let Some(client_id) = helpers::client_for_player(world, killer_oid) else {
        return;
    };
    for script in scripts {
        let mut ctx = QuestCtx::new(world, client_id, killer_oid, npc_oid, script.clone());
        // Java's `onKill(npc, killer, isSummon)` third argument — a handful of
        // scripts set the newly-spawned avenger on the *pet* that landed the
        // blow rather than on its owner.
        ctx.attack_is_summon = is_summon;
        script.on_kill(&mut ctx);
        // `addKillId`'s tail: `sendNpcLogList(killer)` while the list is
        // non-empty and the killer holds the quest. A fresh context, since
        // `on_kill` may have re-targeted its own at a party member.
        let mut ctx = QuestCtx::new(world, client_id, killer_oid, npc_oid, script.clone());
        if ctx.has_qs() {
            let log = script.npc_log_list(&mut ctx);
            if !log.is_empty() {
                ctx.send(server_packets::ex_quest_npc_log_list(script.id(), &log));
            }
        }
    }
}

/// The `onAttack` notification: a registered monster took damage from a
/// player (fired from `combat::npc_receive_damage`, killing blow included).
/// `player_oid` is the quest-acting player — the attacker itself, or a
/// servitor's owner. `skill_id` is the striking skill (`None` for melee) and
/// `is_summon` marks a servitor/pet blow, both surfaced to `on_attack` (Java's
/// `onAttack(npc, player, damage, isSummon, skill)`).
pub(crate) fn notify_attack(
    world: &mut World,
    player_oid: i32,
    npc_oid: i32,
    npc_id: i32,
    skill_id: Option<i32>,
    is_summon: bool,
) {
    crate::scripts::phantom_mask_effect::on_attack(world, player_oid, npc_oid);
    let registry = world.quests.clone();
    let scripts = registry.attack_quests(npc_id);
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
        script.on_attack(&mut ctx);
    }
}

/// The `onSkillSee` notification: a registered NPC witnessed a skill cast by
/// `caster_oid`. Fired from the skill-finish path per affected NPC target.
pub(crate) fn notify_skill_see(
    world: &mut World,
    caster_oid: i32,
    npc_oid: i32,
    npc_id: i32,
    skill_id: i32,
) {
    let registry = world.quests.clone();
    let scripts = registry.skill_see_quests(npc_id);
    if scripts.is_empty() {
        return;
    }
    let Some(client_id) = helpers::client_for_player(world, caster_oid) else {
        return;
    };
    for script in scripts {
        let mut ctx = QuestCtx::new(world, client_id, caster_oid, npc_oid, script.clone());
        script.on_skill_see(&mut ctx, skill_id);
    }
}

/// The `ON_PLAYER_LOGIN` notification (Java `Player.onPlayerEnter` →
/// `EventDispatcher`): fired at the end of the enter-world burst for every
/// global-event script. `npc` is 0.
pub(crate) fn notify_login(world: &mut World, client_id: u32, player: i32) {
    let registry = world.quests.clone();
    for script in registry.global_event_quests() {
        let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
        script.on_login(&mut ctx);
    }
}

/// `ON_CREATURE_TELEPORTED` for a player (`Creature.onTeleported`).
pub(crate) fn notify_player_teleported(world: &mut World, client_id: u32, player: i32) {
    let registry = world.quests.clone();
    for script in registry.global_event_quests() {
        let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
        script.on_player_teleported(&mut ctx);
    }
}

/// The `ON_PLAYER_PRESS_TUTORIAL_MARK` notification
/// (`RequestTutorialQuestionMark` 0x87).
pub(crate) fn notify_tutorial_mark(world: &mut World, client_id: u32, player: i32, mark_id: i32) {
    let registry = world.quests.clone();
    for script in registry.global_event_quests() {
        let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
        script.on_tutorial_mark(&mut ctx, mark_id);
    }
}

/// The `ON_PLAYER_ITEM_PICKUP` notification (fired from
/// `ground_items::pickup_ground_item` after the give).
pub(crate) fn notify_item_pickup(world: &mut World, client_id: u32, player: i32, item_id: i32) {
    let registry = world.quests.clone();
    for script in registry.global_event_quests() {
        let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
        script.on_item_pickup(&mut ctx, item_id);
    }
}

/// The tutorial window's `bypass`/`link` press (`RequestTutorialPassCmdToServer`
/// 0x86 / `RequestTutorialLinkHtml` 0x85): `tutorial_close` closes the window
/// (Java's `TutorialClose` bypass handler), a `Quest <Name> <event>` command
/// fires the quest event with **no NPC** (this is Java's `OnPlayerBypass`
/// path — the tutorial window has no folk NPC behind it).
pub(crate) fn handle_tutorial_bypass(world: &mut World, client_id: u32, bypass: &str) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let bypass = bypass.trim();
    if bypass == "tutorial_close" {
        helpers::send_to_client(world, client_id, server_packets::tutorial_close_html());
        return;
    }
    if let Some(rest) = bypass.strip_prefix("Quest ") {
        let (name, event) = match rest.split_once(' ') {
            Some((n, e)) => (n, e.trim()),
            None => (rest, ""),
        };
        process_quest_event(world, client_id, player, 0, name, event);
    }
}

/// The `onSpawn` notification: a registered NPC just (re)spawned. No player
/// is involved — the ctx carries player/client 0 (see `QuestScript::on_spawn`).
/// Java `CreatureSeeTaskManager.run` — the once-per-second sweep behind
/// `addCreatureSeeId`. Every live watcher NPC scans the 3×3×3 region block
/// around it for creatures (players and NPCs) within its sight range — the
/// template's aggro range, or `AltPartyRange` when the template has none
/// (Java `initSeenCreatures`) — and fires `on_creature_see` once per newly
/// seen creature. The seen-set persists until the watcher despawns (a fresh
/// spawn starts blank), exactly like Java's per-creature `_seenCreatures`.
pub(crate) fn handle_creature_see_sweep(world: &mut World) {
    let registry = world.quests.clone();
    let mut watchers: Vec<(
        i32,
        i32,
        crate::world::Region,
        crate::model::components::space::Position,
    )> = Vec::new();
    world.objects.for_each_mut::<(
        &crate::model::npc::Npc,
        &crate::model::components::space::Position,
        &crate::model::components::stats::Vitals,
        &crate::model::components::space::RegionCell,
    )>(|(n, p, v, r)| {
        if !v.dead && registry.has_creature_see(n.npc_id) {
            watchers.push((n.object_id, n.npc_id, r.0, *p));
        }
    });
    for (npc_oid, npc_id, region, pos) in watchers {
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
            crate::geo::distance::within_3d_xyz(world, oid, pos.x, pos.y, pos.z, range)
        };
        let mut fresh: Vec<i32> = Vec::new();
        // Players in the surrounding block (Java skips invisible ones).
        for pid in world.players_visible_from(region).collect::<Vec<_>>() {
            let hidden = world
                .objects
                .get_component::<crate::model::components::player::AdminFlags>(&pid)
                .is_some_and(|f| f.hidden);
            if !hidden && in_sight(world, pid) {
                fresh.push(pid);
            }
        }
        // NPCs in the surrounding block.
        for cell in crate::world::neighbor_regions(region) {
            if let Some(list) = world.npc_regions.get(&cell) {
                for &noid in list {
                    if noid != npc_oid && in_sight(world, noid) {
                        fresh.push(noid);
                    }
                }
            }
        }
        if world
            .objects
            .get_component::<crate::model::components::space::SeenCreatures>(&npc_oid)
            .is_none()
        {
            world.objects.add_components(
                &npc_oid,
                crate::model::components::space::SeenCreatures::default(),
            );
        }
        let newly: Vec<i32> = {
            let Some(seen) = world
                .objects
                .get_component_mut::<crate::model::components::space::SeenCreatures>(&npc_oid)
            else {
                continue;
            };
            fresh.into_iter().filter(|&c| seen.0.insert(c)).collect()
        };
        for creature in newly {
            let is_player = world
                .objects
                .has_component::<crate::model::Player>(&creature);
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

pub(crate) fn notify_spawn(world: &mut World, npc_oid: i32, npc_id: i32) {
    let registry = world.quests.clone();
    let scripts = registry.spawn_quests(npc_id);
    for script in scripts {
        let mut ctx = QuestCtx::new(world, 0, 0, npc_oid, script.clone());
        script.on_spawn(&mut ctx);
    }
}

/// `ON_SUMMON_SPAWN` (`Summon.onSpawn`): a registered servitor or pet came
/// out for `owner`.
pub(crate) fn notify_summon_spawn(world: &mut World, owner: i32, summon_oid: i32, npc_id: i32) {
    let registry = world.quests.clone();
    let client_id = crate::game_loop::helpers::client_for_player(world, owner).unwrap_or(0);
    for script in registry.summon_spawn_quests(npc_id) {
        let mut ctx = QuestCtx::new(world, client_id, owner, summon_oid, script.clone());
        script.on_summon_spawn(&mut ctx);
    }
}

/// `ON_NPC_DESPAWN` (`Npc.onDecay`): a registered NPC is leaving the world.
pub(crate) fn notify_npc_despawn(world: &mut World, npc_oid: i32, npc_id: i32) {
    let registry = world.quests.clone();
    for script in registry.despawn_quests(npc_id) {
        let mut ctx = QuestCtx::new(world, 0, 0, npc_oid, script.clone());
        script.on_npc_despawn(&mut ctx);
    }
}

/// `ON_NPC_MOVE_FINISHED` (`CreatureAI.onActionArrived`): a registered NPC
/// reached its move-to destination. No player is involved.
pub(crate) fn notify_move_finished(world: &mut World, npc_oid: i32, npc_id: i32) {
    let registry = world.quests.clone();
    for script in registry.move_finished_quests(npc_id) {
        let mut ctx = QuestCtx::new(world, 0, 0, npc_oid, script.clone());
        script.on_move_finished(&mut ctx);
    }
}

/// The in-context player for a creature notification: the creature itself when
/// it is a player.
fn ctx_player_of(world: &World, creature: i32) -> (i32, u32) {
    match helpers::client_for_player(world, creature) {
        Some(client_id) => (creature, client_id),
        None if world
            .objects
            .has_component::<crate::model::Player>(&creature) =>
        {
            (creature, 0)
        }
        None => (0, 0),
    }
}

/// `ON_CREATURE_ZONE_ENTER` on a script-listened zone.
pub(crate) fn notify_enter_zone(world: &mut World, creature: i32, zone_id: i32) {
    let registry = world.quests.clone();
    let (player, client_id) = ctx_player_of(world, creature);
    let by_name = world
        .data
        .zone_data
        .by_id(zone_id)
        .map(|z| registry.enter_zone_name_quests(&z.name))
        .unwrap_or_default();
    for script in registry
        .enter_zone_quests(zone_id)
        .into_iter()
        .chain(by_name)
    {
        let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
        script.on_enter_zone(&mut ctx, creature, zone_id);
    }
}

/// The `ON_INSTANCE_*` events, fired on the instance's template. `player` is
/// the creator, the entering or leaving player, or 0.
#[derive(Clone, Copy)]
pub(crate) enum InstanceEvent {
    Created,
    Enter,
    Leave,
    Destroy,
    StatusChange(i32),
}

pub(crate) fn notify_instance(
    world: &mut World,
    event: InstanceEvent,
    instance_id: i32,
    player: i32,
) {
    let Some(template_id) = world.instances.get(instance_id).map(|i| i.template_id) else {
        return;
    };
    let registry = world.quests.clone();
    let (player, client_id) = ctx_player_of(world, player);
    for script in registry.instance_quests(template_id) {
        let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
        match event {
            InstanceEvent::Created => script.on_instance_created(&mut ctx, instance_id),
            InstanceEvent::Enter => script.on_instance_enter(&mut ctx, instance_id),
            InstanceEvent::Leave => script.on_instance_leave(&mut ctx, instance_id),
            InstanceEvent::Destroy => script.on_instance_destroy(&mut ctx, instance_id),
            InstanceEvent::StatusChange(status) => {
                script.on_instance_status_change(&mut ctx, instance_id, status);
            }
        }
    }
}

/// Every script's `onLoad`, in registration order.
pub(crate) fn notify_load(world: &mut World) {
    let registry = world.quests.clone();
    for script in registry.all() {
        let mut ctx = QuestCtx::new(world, 0, 0, 0, script.clone());
        script.on_load(&mut ctx);
    }
}

/// Java `Quest.unload()`: the quest timers and the timer executor's holders
/// are cancelled and the script leaves the registry with all its listeners.
/// No port script has an `onSave` to run first.
pub(crate) fn unload_script(world: &mut World, name: &str) {
    world
        .objects
        .for_each_mut::<&mut QuestTimerSeqs>(|mut t| t.0.retain(|(q, _), _| *q != name));
    super::timers::cancel_all_timers(world, name);
    world.quests = std::sync::Arc::new(world.quests.without(name, &world.data.new_quests));
}

/// Java `Quest.reload()`: unload, then the engine runs the script file again.
/// The new instance registers after every other script and its constructor
/// runs again, so `onLoad` and the grand-boss status read repeat (spawns
/// they make happen a second time, as in Java).
pub(crate) fn reload_script(world: &mut World, script: std::sync::Arc<dyn QuestScript>) {
    unload_script(world, script.name());
    world.quests = std::sync::Arc::new(world.quests.with(script.clone(), &world.data.new_quests));
    let mut ctx = QuestCtx::new(world, 0, 0, 0, script.clone());
    script.on_load(&mut ctx);
    script.on_grand_bosses_loaded(&mut ctx);
}

/// Java `ScriptManager.reloadAllScripts`: every script unloaded, then the
/// whole script list executed again, scripts unloaded earlier included, each
/// constructor running its load hooks.
pub(crate) fn reload_all_scripts(world: &mut World) {
    for script in world.quests.all() {
        unload_script(world, script.name());
    }
    let mut registry = crate::scripts::build_registry();
    registry.add_new_quest_hooks(&world.data.new_quests);
    world.quests = std::sync::Arc::new(registry);
    notify_load(world);
    notify_grand_bosses_loaded(world);
}

/// Every script's [`QuestScript::on_grand_bosses_loaded`], once the
/// `grandboss_data` rows are in.
pub(crate) fn notify_grand_bosses_loaded(world: &mut World) {
    let registry = world.quests.clone();
    for script in registry.all() {
        let mut ctx = QuestCtx::new(world, 0, 0, 0, script.clone());
        script.on_grand_bosses_loaded(&mut ctx);
    }
}

/// `ON_CREATURE_ZONE_EXIT` on a script-listened zone.
pub(crate) fn notify_exit_zone(world: &mut World, creature: i32, zone_id: i32) {
    let registry = world.quests.clone();
    let (player, client_id) = ctx_player_of(world, creature);
    for script in registry.exit_zone_quests(zone_id) {
        let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
        script.on_exit_zone(&mut ctx, creature, zone_id);
    }
}

/// `ON_CREATURE_DEATH` on an NPC (`Creature.doDie`, right after the dead
/// flag is set), whatever the killer. The killer is the in-context player
/// when it is one.
pub(crate) fn notify_creature_death(world: &mut World, npc_oid: i32, npc_id: i32, killer: i32) {
    let registry = world.quests.clone();
    let scripts = registry.creature_death_quests(npc_id);
    if scripts.is_empty() {
        return;
    }
    let (player, client_id) = ctx_player_of(world, killer);
    for script in scripts {
        let mut ctx = QuestCtx::new(world, client_id, player, npc_oid, script.clone());
        script.on_creature_death(&mut ctx, killer);
    }
}

/// `ON_PLAYER_QUEST_ACCEPT`, from `QuestState.startQuest`. Java notifies
/// asynchronously; here it runs right after the start's own packets.
pub(crate) fn notify_quest_accept(world: &mut World, player: i32, quest_id: i32) {
    let client_id = helpers::client_for_player(world, player).unwrap_or(0);
    let registry = world.quests.clone();
    for script in registry.global_event_quests() {
        let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
        script.on_quest_accept(&mut ctx, quest_id);
    }
}

/// `ON_PLAYER_QUEST_COMPLETE`, from `QuestState.exitQuest(repeatable,
/// playExitQuest)`. Java notifies asynchronously; here it runs right after
/// the exit.
pub(crate) fn notify_quest_complete(
    world: &mut World,
    player: i32,
    quest_id: i32,
    kind: super::QuestType,
) {
    let client_id = helpers::client_for_player(world, player).unwrap_or(0);
    let registry = world.quests.clone();
    for script in registry.global_event_quests() {
        let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
        script.on_quest_complete(&mut ctx, quest_id);
    }
    // `QuestDailyMissionHandler`, on `Containers.Players()`.
    crate::game_loop::character::daily_missions::on_quest_complete(world, player, kind);
}

/// `ON_PLAYER_PROFESSION_CHANGE` (`Player.setClassTemplate`).
pub(crate) fn notify_profession_change(world: &mut World, player: i32) {
    let client_id = helpers::client_for_player(world, player).unwrap_or(0);
    let registry = world.quests.clone();
    for script in registry.global_event_quests() {
        let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
        script.on_profession_change(&mut ctx);
    }
}

/// `ON_PLAYER_ITEM_ADD` on the item's template (`PlayerInventory.addItem`).
pub(crate) fn notify_item_add(world: &mut World, player: i32, item_id: i32) {
    let registry = world.quests.clone();
    let scripts = registry.item_add_quests(item_id);
    if scripts.is_empty() {
        return;
    }
    let client_id = helpers::client_for_player(world, player).unwrap_or(0);
    for script in scripts {
        let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
        script.on_item_add(&mut ctx, item_id);
    }
}

/// `ON_PLAYER_LEVEL_CHANGED` (`PlayerStat.addLevel`, either direction).
pub(crate) fn notify_level_changed(world: &mut World, player: i32, old_level: i32, new_level: i32) {
    let client_id = helpers::client_for_player(world, player).unwrap_or(0);
    let registry = world.quests.clone();
    for script in registry.global_event_quests() {
        let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
        script.on_level_changed(&mut ctx, old_level, new_level);
    }
}

/// `RequestChangeToAwakenedClass` (ex 0xA2): an accepted awakening fires
/// `ON_PLAYER_CHANGE_TO_AWAKENED_CLASS` at the global listeners, a refusal
/// answers `ActionFailed`.
pub(crate) fn handle_request_change_to_awakened_class(
    world: &mut World,
    client_id: u32,
    body: &[u8],
) {
    let Some(change) = commons::network::PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if change != 1 {
        helpers::send_action_failed(world, client_id);
        return;
    }
    let registry = world.quests.clone();
    for script in registry.global_event_quests() {
        let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
        script.on_change_to_awakened_class(&mut ctx);
    }
}

/// `ScheduledTask::QuestTimer` firing: seq-check against `QuestTimerSeqs`,
/// then `on_timer`.
pub(crate) fn handle_quest_timer(
    world: &mut World,
    quest: &'static str,
    name: &str,
    player: i32,
    npc: i32,
    seq: u64,
) {
    let live = world
        .objects
        .get_component::<QuestTimerSeqs>(&player)
        .and_then(|t| t.0.get(&(quest, name.to_string())).copied());
    if live != Some(seq) {
        return; // cancelled or superseded
    }
    if let Some(t) = world.objects.get_component_mut::<QuestTimerSeqs>(&player) {
        t.0.remove(&(quest, name.to_string()));
    }
    let Some(client_id) = helpers::client_for_player(world, player) else {
        return;
    };
    let registry = world.quests.clone();
    let Some(script) = registry.by_name(quest) else {
        return;
    };
    let mut ctx = QuestCtx::new(world, client_id, player, npc, script.clone());
    script.on_timer(&mut ctx, name);
}

/// `RequestQuestList` (0x62, G33): the client opened its quest journal — resend
/// the `QuestList` (Java `player.sendPacket(new QuestList(player))`). Empty body.
pub(crate) fn handle_request_quest_list(world: &World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(quests) = world.objects.get_component::<Quests>(&player) else {
        return;
    };
    let pkt = ew::quest_list(quests, &world.quests);
    helpers::send_to_client(world, client_id, pkt);
}

/// `RequestQuestAbort` (0x63): the quest UI's Abandon button —
/// `qs.exitQuest(true)` + `QuestList`, no sound, then `onQuestAborted`. The
/// list goes out for any existing state, started or not.
pub(crate) fn handle_request_quest_abort(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = crate::network::client_packets::quests::RequestQuestAbort::read(body) else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let registry = world.quests.clone();
    let Some(script) = registry.by_id(pkt.quest_id) else {
        return;
    };
    let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
    if !ctx.has_qs() {
        return;
    }
    ctx.exit_quest(true, false);
    ctx.send_quest_list();
    script.on_quest_aborted(&mut ctx);
}

/// Which `Event` lifecycle call [`notify_event`] makes.
pub(crate) enum EventCall<'a> {
    Start,
    Stop,
    Bypass(&'a str),
}

/// `((Event) ScriptManager.getScript(name)).eventStart/eventStop/eventBypass`.
/// `None` when no event script has that name.
pub(crate) fn notify_event(
    world: &mut World,
    client_id: u32,
    player: i32,
    name: &str,
    call: EventCall,
) -> Option<bool> {
    let registry = world.quests.clone();
    let script = registry.by_name(name).filter(|s| s.is_event())?;
    let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
    Some(match call {
        EventCall::Start => script.event_start(&mut ctx),
        EventCall::Stop => script.event_stop(&mut ctx),
        EventCall::Bypass(bypass) => script.event_bypass(&mut ctx, bypass),
    })
}

/// `player.getQuestState(script.getName())` worked from outside a script
/// callback (the admin quest editor): `f` runs on the script's context for
/// `player`, with no NPC.
pub(crate) fn with_player_quest<R>(
    world: &mut World,
    player: i32,
    script: Arc<dyn QuestScript>,
    f: impl FnOnce(&mut QuestCtx<'_>) -> R,
) -> R {
    let client_id = helpers::client_for_player(world, player).unwrap_or(0);
    let mut ctx = QuestCtx::new(world, client_id, player, 0, script);
    f(&mut ctx)
}

/// `RequestAddExpandQuestAlarm` (0xD0:0x7D): `Quest.sendNpcLogList` for the
/// quest id, while the player holds the quest — sent even when the list is
/// empty, unlike the kill tail.
pub(crate) fn handle_add_expand_quest_alarm(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(quest_id) = commons::network::PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(script) = world.quests.by_id(quest_id) else {
        return;
    };
    let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
    if ctx.has_qs() {
        let log = script.npc_log_list(&mut ctx);
        ctx.send(server_packets::ex_quest_npc_log_list(script.id(), &log));
    }
}
