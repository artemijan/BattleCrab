//! Entry points: the `ScriptLink` bypass router, the `notify_*` event hooks,
//! the creature-see sweep, quest timers and the list/abort packets.

use super::QuestCtx;
use super::QuestScript;
use super::no_quest_html;
use super::send_no_quest_html;
use super::show_result;
use crate::game_loop::{helpers, npc};

use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::components::player::{LastFolkNpc, LastQuestNpc};
use data::model::components::social::Quests;
use data::model::quest::state;
use network::enter_world as ew;
use network::server_packets;
use std::sync::Arc;
use tracing::warn;
/// The `ScriptLink` bypass handler: `Script` (chooser), `Script <Name>`
/// (talk), `Script <Name> <event>` (html-button event, through
/// [`process_page_event`], which picks its own NPC). `command` is the full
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
        process_page_event(world, client_id, player, npc_oid, name, event.trim());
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
/// `02` ("… (In Progress)"). Listing such a quest in its completed state
/// renders a *blank* grey button that answers `noquest.htm` when clicked. Java never reaches that button because this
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

/// Port of `Quest.getNpcStringId()`: the NpcString block holding a quest's
/// name (`<id>01` / `02` / `03` = can start / in progress / completed). Quests
/// above 10000 keep their names 5000 lower (Q10393 -> 539301 "|Lv. 46 - 51|
/// Kekropus' Letter: A Clue Completed"); the raw quest id named strings the
/// client does not have, so every button showed an icon with no label. (Java's
/// `_questNameNpcStringId` override is never set on this chronicle.)
pub(super) fn quest_name_npc_string_id(quest_id: i32) -> i32 {
    if quest_id > 10000 {
        quest_id - 5000
    } else {
        quest_id
    }
}

/// `QuestLink.showQuestChooseWindow`: one `<button>` per quest, colored and
/// labeled by state (`<fstring>{nameId}01/02/03</fstring>`, client-side
/// strings, `nameId` from [`QuestScript::npc_string_id`]). A single *available*
/// quest short-circuits straight to it.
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
    for q in quests {
        let button = |sb: &mut String, color: &str, suffix: &str| {
            sb.push_str(&format!(
                "<font color=\"{color}\"><button icon=\"quest\" align=\"left\" \
                 action=\"bypass npc_{npc_oid}_Script {}\"><fstring>{}{suffix}</fstring></button></font>",
                q.name(),
                q.npc_string_id(),
            ));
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
            // `qs == null || qs.isCreated() || (qs.isCompleted() &&
            // qs.isNowAvailable())`: a repeatable quest whose restart time
            // has passed is offered again like a new one.
            None | Some((state::CREATED, _, _)) | Some((_, _, true)) => {
                if !registry.is_start_npc(q.name(), npc_id) {
                    continue;
                }
                let created = !matches!(qstate, Some((_, _, true)));
                let gate = {
                    let mut ctx = QuestCtx::new(world, client_id, player, npc_oid, q.clone());
                    q.start_condition_html(&mut ctx)
                };
                // `ScriptLink`: an empty start-condition page (a race or
                // class gate) hides the quest rather than listing it red.
                // `getStartConditionHtml` answers null for a quest state past
                // CREATED, so a restartable one is only sorted green or red
                // (`canStartQuest`).
                if created && gate.as_deref() == Some("") {
                    continue;
                }
                if gate.is_none() {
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
/// `on_talk`. A real quest (`1 <= id < 20000`) first passes Java's two
/// guards: no talk at weight penalty 3 or with the inventory over 90% full
/// (quest items counted), and no new quest past 40 active ones.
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
        // `getAllActiveQuests()`: the started quests with an id above 1.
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
    // `ScriptLink.showQuestWindow`'s tail: ActionFailed after `notifyTalk`,
    // "to avoid that the client wait another packet".
    helpers::send_action_failed(world, client_id);
}

/// [`process_page_event`] for an event no NPC's page offered.
pub(crate) fn process_script_event(
    world: &mut World,
    client_id: u32,
    player: i32,
    name: &str,
    event: &str,
) {
    process_page_event(world, client_id, player, 0, name, event);
}

/// `Player.processScriptEvent`: the event goes to the last folk NPC when it
/// is within 2D interaction distance, else to the last quest-talk NPC under
/// the same range check, else nowhere. `page_npc` is the NPC whose page
/// offered the button, 0 for none.
///
/// Deliberate differences from Java, which hands any script's event to
/// whatever NPC was clicked last:
/// - The NPC has to be the script's own ([`QuestRegistry::speaks_through`]) or
///   `page_npc`. The second half is for the pages that carry another script's
///   button: the instance entrances on quest pages, the default chat pages.
///   The first of the two in range that qualifies is taken, and `page_npc`
///   itself after them.
/// - A seasonal event's script answers only while the event is on. Its NPCs
///   are gone outside it, but one a GM spawned would still trade.
/// - An event that is a piece of html or a path is dropped
///   ([`is_plain_event`]): many scripts answer with the event's own text, as
///   the page to show.
///
/// [`QuestRegistry::speaks_through`]: super::QuestRegistry::speaks_through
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

/// Whether an event a client sent is only a name with its arguments: no html
/// and no way out of the script's page folder. No page of the datapack sends
/// one with any of these.
fn is_plain_event(event: &str) -> bool {
    !event.contains(['<', '>', '/', '\\']) && !event.contains("..")
}

/// Whether `script` belongs to a seasonal event that is not on now. False for
/// every other script, those of the `events` folder that run all year round
/// (birthdays, the town shrines) among them.
fn is_event_over(world: &World, script: &str) -> bool {
    crate::game_loop::events::long_time_event::EVENT_SCRIPTS.contains(&script)
        && !world.long_time_events.is_event_period(script)
}

/// `Quest.notifyEvent` → `onEvent`. Also the engine's own notifications
/// (`ScriptManager.getScript(name).notifyEvent(event, npc, null)`), with no
/// client and no player.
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

/// `ON_NPC_HATE` (`AttackableAI.thinkActive`'s aggro scan): whether every
/// listening script lets `npc_oid` hate `player_oid`. With no listener the
/// answer is yes.
pub(crate) fn notify_npc_hate(
    world: &mut World,
    npc_oid: i32,
    npc_id: i32,
    player_oid: i32,
) -> bool {
    let registry = world.quests.clone();
    let scripts = registry.npc_hate_quests(npc_id);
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

/// `ON_SUMMON_SPAWN`: a servitor came out for `owner_oid`.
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
    damage: f64,
) {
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
        ctx.attack_damage = damage;
        script.on_attack(&mut ctx);
    }
}

/// The `onSkillSee` notification: a registered NPC witnessed a skill cast by
/// `caster_oid` — the player behind the cast (Java's `player`), with
/// `is_summon` when their pet or servitor cast it. Fired from the
/// skill-finish path for each NPC within 1000 of the player.
#[allow(clippy::too_many_arguments)]
pub(crate) fn notify_skill_see(
    world: &mut World,
    caster_oid: i32,
    npc_oid: i32,
    npc_id: i32,
    skill_id: i32,
    skill_level: i32,
    targets: &[i32],
    is_summon: bool,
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
        // `onSkillSee`'s `isSummon`, read through the same accessor as
        // `onAttack`'s and `onKill`'s.
        ctx.attack_is_summon = is_summon;
        script.on_skill_see(&mut ctx, skill_id, skill_level, targets);
    }
}

/// The `ON_OLYMPIAD_MATCH_RESULT` notification to one fighter: won, lost, or
/// `None` for a tie.
pub(crate) fn notify_olympiad_match_result(world: &mut World, player: i32, won: Option<bool>) {
    let Some(client_id) = helpers::client_for_player(world, player) else {
        return;
    };
    let registry = world.quests.clone();
    for script in registry.olympiad_result_quests() {
        let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
        script.on_olympiad_match_result(&mut ctx, won);
    }
}

/// The `ON_CEREMONY_OF_CHAOS_MATCH_RESULT` notification to one challenger.
pub(crate) fn notify_ceremony_match_result(world: &mut World, player: i32) {
    let Some(client_id) = helpers::client_for_player(world, player) else {
        return;
    };
    let registry = world.quests.clone();
    for script in registry.ceremony_result_quests() {
        let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
        script.on_ceremony_match_result(&mut ctx);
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

/// The player has enchanted, augmented, ensouled or given an attribute to an
/// `item_id` of theirs.
pub(crate) fn notify_item_improved(world: &mut World, client_id: u32, player: i32, item_id: i32) {
    let registry = world.quests.clone();
    for script in registry.global_event_quests() {
        let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
        script.on_item_improved(&mut ctx, item_id);
    }
}

/// The `ON_ITEM_CREATE` notification: the player has made `item_id` (Java
/// `ItemManager.createItem` → the template's listeners).
pub(crate) fn notify_item_create(world: &mut World, client_id: u32, player: i32, item_id: i32) {
    let registry = world.quests.clone();
    for script in registry.item_create_quests(item_id) {
        let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
        script.on_item_create(&mut ctx, item_id);
    }
}

/// Runs the item listeners queued this tick in
/// [`World::pending_item_events`]: `ON_PLAYER_ITEM_ADD` for every add, and
/// `ON_ITEM_CREATE` when a new instance was made. Java fires both with
/// `notifyEventAsync`, so they run after the code that gave the item. A
/// player gone by then is skipped (Java's `actor` is still there, but every
/// listener only moves the player's own quest on).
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

/// The `ON_PLAYER_FISHING` notification, for a player with a client.
pub(crate) fn notify_fishing(world: &mut World, player: i32, win: bool) {
    let Some(client_id) = helpers::client_for_player(world, player) else {
        return;
    };
    let registry = world.quests.clone();
    for script in registry.global_event_quests() {
        let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
        script.on_fishing(&mut ctx, win);
    }
}

/// `ON_ATTACKABLE_KILL` on `GLOBAL_MONSTERS`: `killer` has killed a monster,
/// whichever it is.
pub(crate) fn notify_monster_kill(world: &mut World, killer: i32, npc: i32) {
    let Some(client_id) = helpers::client_for_player(world, killer) else {
        return;
    };
    let registry = world.quests.clone();
    for script in registry.global_event_quests() {
        let mut ctx = QuestCtx::new(world, client_id, killer, npc, script.clone());
        script.on_monster_kill(&mut ctx);
    }
}

/// `ON_PLAYER_SUMMON_AGATHION` and `ON_PLAYER_UNSUMMON_AGATHION`.
pub(crate) fn notify_agathion(world: &mut World, player: i32, agathion_id: i32, summoned: bool) {
    let Some(client_id) = helpers::client_for_player(world, player) else {
        return;
    };
    let registry = world.quests.clone();
    for script in registry.global_event_quests() {
        let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
        script.on_agathion(&mut ctx, agathion_id, summoned);
    }
}

/// `ON_PLAYER_CHAT` for a line on the world channel.
pub(crate) fn notify_world_chat(world: &mut World, player: i32) {
    let Some(client_id) = helpers::client_for_player(world, player) else {
        return;
    };
    let registry = world.quests.clone();
    for script in registry.global_event_quests() {
        let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
        script.on_world_chat(&mut ctx);
    }
}

/// `ON_PLAYER_SOCIAL_ACTION`.
pub(crate) fn notify_social_action(world: &mut World, player: i32, action_id: i32) {
    let Some(client_id) = helpers::client_for_player(world, player) else {
        return;
    };
    let registry = world.quests.clone();
    for script in registry.global_event_quests() {
        let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
        script.on_social_action(&mut ctx, action_id);
    }
}

/// `ON_PLAYER_ABILITY_POINTS_CHANGED`.
pub(crate) fn notify_ability_points_changed(world: &mut World, player: i32) {
    let Some(client_id) = helpers::client_for_player(world, player) else {
        return;
    };
    let registry = world.quests.clone();
    for script in registry.global_event_quests() {
        let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
        script.on_ability_points_changed(&mut ctx);
    }
}

/// `ON_CASTLE_SIEGE_FINISH`, for one `player` on the battlefield.
pub(crate) fn notify_castle_siege_finish(world: &mut World, player: i32) {
    let Some(client_id) = helpers::client_for_player(world, player) else {
        return;
    };
    let registry = world.quests.clone();
    for script in registry.global_event_quests() {
        let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
        script.on_castle_siege_finish(&mut ctx);
    }
}

/// `Item.onBypassFeedback` without an event (`item_<objectId>_Script <Name>`):
/// the item template's `ON_ITEM_TALK` listeners, whatever name the link
/// carries, as in Java.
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

/// The tutorial window's `bypass`/`link` press (`RequestTutorialPassCmdToServer`
/// / `RequestTutorialLinkHtml`). Both run the command the way Java's handlers
/// do with no NPC behind it: `admin_` goes to the admin handler, anything
/// else to the bypass handler its first word names, with a null target
/// (`tutorial_close`, `Script <Name> <event>`, `Link`, `player_help`, …).
/// Only the bypass press (`fire_bypass_event`) then notifies the
/// `ON_PLAYER_BYPASS` listeners.
///
/// Deliberate difference from Java, which runs whatever these packets carry:
/// the press must be one the open tutorial page offered, and it charges the
/// `ServerBypass` flood slot like any other button. `tutorial_close` needs no
/// page: it only shuts the player's own window, and the scripts drop the
/// page's actions before the client has shut it.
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
        notify_player_bypass(world, client_id, player, bypass);
    }
}

/// The `onSpawn` notification: a registered NPC just (re)spawned. No player
/// is involved — the ctx carries player/client 0 (see `QuestScript::on_spawn`).
/// `decayMe` on a teleport: every watcher forgets the creature
/// (`FORGET_OBJECT` → `removeSeenCreature`) and sees it anew where it lands.
pub(crate) fn forget_seen_creature(world: &mut World, creature: i32) {
    world
        .objects
        .for_each_mut::<&mut data::model::components::space::SeenCreatures>(|mut seen| {
            seen.0.remove(&creature);
        });
}

/// Java `CreatureSeeTaskManager.run` — the once-per-second sweep behind
/// `addCreatureSeeId`. Every live watcher NPC scans the 3×3×3 region block
/// around it for creatures (players and NPCs) within its sight range — the
/// template's aggro range, or `AltPartyRange` when the template has none
/// (Java `initSeenCreatures`) — and fires `on_creature_see` once per newly
/// seen creature. One that leaves the block is forgotten and seen anew when it
/// comes back, like one that teleports ([`forget_seen_creature`]).
pub(crate) fn handle_creature_see_sweep(world: &mut World) {
    let is_teleporting = |world: &World, oid: i32| {
        world
            .objects
            .get_component::<data::model::Player>(&oid)
            .is_some_and(|p| p.teleporting)
    };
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
        // `updateSeenCreatures`: "Check if region and its neighbors are
        // active." — a watcher with no player around sees nothing.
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
        // Players in the surrounding block (Java skips invisible ones).
        for pid in world.players_visible_from(region).collect::<Vec<_>>() {
            let hidden = world
                .objects
                .get_component::<data::model::components::player::AdminFlags>(&pid)
                .is_some_and(|f| f.hidden);
            if !hidden && !is_teleporting(world, pid) && in_sight(world, pid) {
                fresh.push(pid);
            }
        }
        // NPCs in the surrounding block.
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

pub(crate) fn notify_spawn(world: &mut World, npc_oid: i32, npc_id: i32) {
    let registry = world.quests.clone();
    let scripts = registry.spawn_quests(npc_id);
    for script in scripts {
        let mut ctx = QuestCtx::new(world, 0, 0, npc_oid, script.clone());
        script.on_spawn(&mut ctx);
    }
}

/// `ON_TRAP_ACTION`, `TRAP_TRIGGERED`.
pub(crate) fn notify_trap_triggered(world: &mut World, trap_oid: i32) {
    let Some(npc_id) = crate::game_loop::npc::npc_id_of(world, trap_oid) else {
        return;
    };
    let registry = world.quests.clone();
    for script in registry.trap_quests(npc_id) {
        let mut ctx = QuestCtx::new(world, 0, 0, trap_oid, script.clone());
        script.on_trap_triggered(&mut ctx);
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

/// `ON_NPC_MOVE_NODE_ARRIVED` (`WalkingManager.onArrived`). No player is
/// involved.
pub(crate) fn notify_node_arrived(world: &mut World, npc_oid: i32, npc_id: i32) {
    let registry = world.quests.clone();
    for script in registry.node_arrived_quests(npc_id) {
        let mut ctx = QuestCtx::new(world, 0, 0, npc_oid, script.clone());
        script.on_node_arrived(&mut ctx);
    }
}

/// `ON_NPC_MOVE_ROUTE_FINISHED` (`WalkingManager.onArrived` at the last node
/// of a non-repeating route). No player is involved.
pub(crate) fn notify_route_finished(world: &mut World, npc_oid: i32, npc_id: i32) {
    let registry = world.quests.clone();
    for script in registry.route_finished_quests(npc_id) {
        let mut ctx = QuestCtx::new(world, 0, 0, npc_oid, script.clone());
        script.on_route_finished(&mut ctx);
    }
}

/// `RequestBypassToServer`'s `menu_select` branch: the last folk NPC, if the
/// player can interact with it and it has a listener, gets
/// `OnNpcMenuSelect(ask, reply)`. A malformed command is dropped (Java's
/// `parseInt` throws and the packet ends).
pub(crate) fn notify_menu_select(
    world: &mut World,
    client_id: u32,
    player_oid: i32,
    npc_oid: i32,
    command: &str,
) {
    let Some(npc_id) = world
        .objects
        .get_component::<data::model::npc::Npc>(&npc_oid)
        .map(|n| n.npc_id)
    else {
        return;
    };
    let registry = world.quests.clone();
    let scripts = registry.menu_select_quests(npc_id);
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

/// `menu_select?ask=<int>&reply=<int>`: the first two parameters' values.
fn parse_menu_select(command: &str) -> Option<(i32, i32)> {
    let query = &command[command.find('?')? + 1..];
    let mut parts = query.split('&');
    let value = |p: Option<&str>| p?.split('=').nth(1)?.trim().parse::<i32>().ok();
    let ask = value(parts.next())?;
    let reply = value(parts.next())?;
    Some((ask, reply))
}

/// The in-context player for a creature notification: the creature itself when
/// it is a player.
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

/// `ON_CREATURE_ZONE_ENTER` on a script-listened zone.
pub(crate) fn notify_enter_zone(world: &mut World, creature: i32, zone_id: i32) {
    notify_zone(world, creature, zone_id, true);
}

/// `ON_CREATURE_ZONE_EXIT` on a script-listened zone.
pub(crate) fn notify_exit_zone(world: &mut World, creature: i32, zone_id: i32) {
    notify_zone(world, creature, zone_id, false);
}

/// The zone's enter (`enter`) or exit listeners; an NPC is heard only by the
/// scripts that ask for it (`zone_hears_npcs`).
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

/// `ON_CREATURE_DAMAGE_RECEIVED` (and `ON_CREATURE_ATTACKED`) on an NPC, from
/// `Creature.reduceCurrentHp`, whoever struck. The first script answering a
/// `DamageReturn` sets the damage.
pub(crate) fn notify_damage_received(
    world: &mut World,
    npc_oid: i32,
    attacker: i32,
    damage: f64,
    skill: bool,
) -> Option<super::DamageReturn> {
    let npc_id = crate::game_loop::npc::npc_id_of(world, npc_oid)?;
    let registry = world.quests.clone();
    let scripts = registry.damage_received_quests(npc_id);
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

/// `InstanceScript.onEnter` for a player just moved into `instance_id`.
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

/// `InstanceScript.onInstanceLeave` for a player just out of `instance_id`.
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

/// `InstanceScript.showHtmlFile(player, html)` for an entry refused: the page
/// comes from the script that handles the template.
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

/// `ON_PLAYER_LEVEL_CHANGED` (`PlayerStat.addLevel`, either direction).
pub(crate) fn notify_level_changed(world: &mut World, player: i32, old_level: i32, new_level: i32) {
    let client_id = helpers::client_for_player(world, player).unwrap_or(0);
    let registry = world.quests.clone();
    for script in registry.global_event_quests() {
        let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
        script.on_level_changed(&mut ctx, old_level, new_level);
    }
}

/// `RequestCallToChangeClass`: the player answers the call to awaken.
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

/// `ScheduledTask::QuestTimer` firing (`QuestTimer.ScheduleTimerTask.run`):
/// seq-check against `World::quest_timers` (a one-shot leaves it, a
/// repeating one re-arms), then `notifyEvent(name, npc, player)` → `on_timer`.
/// Either side may be 0: a player-less timer runs with no player and no
/// client.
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
    // A player's timers are stopped at logout (`Player.deleteMe`).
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

/// `RequestQuestList` (0x62, G33): the client opened its quest journal — resend
/// the `QuestList` (Java `player.sendPacket(new QuestList(player))`). Empty body.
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

/// `RequestQuestAbort` (0x63): the quest UI's Abandon button. For any quest
/// state the player holds: `exitQuest(QuestType.REPEATABLE)` (a no-op unless
/// the quest is started — it then forgets it and sends a `QuestList`), a
/// second `QuestList`, then the script's `onQuestAborted`. No sound.
pub(crate) fn handle_request_quest_abort(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = network::client_packets::quests::RequestQuestAbort::read(body) else {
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
    if ctx.has_qs() {
        ctx.exit_quest_type(super::QuestType::Repeatable, false);
        ctx.send_quest_list();
        script.on_quest_aborted(&mut ctx);
    }
}

/// `RequestAddExpandQuestAlarm` → `Quest.sendNpcLogList`: the quest's kill
/// counters, sent (even empty) while the player holds the quest.
pub(crate) fn send_npc_log_list(world: &mut World, client_id: u32, player: i32, quest_id: i32) {
    let registry = world.quests.clone();
    let Some(script) = registry.by_id(quest_id) else {
        return;
    };
    let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
    if ctx.has_qs() {
        let log = script.npc_log_list(&mut ctx);
        ctx.send(server_packets::ex_quest_npc_log_list(script.id(), &log));
    }
}
