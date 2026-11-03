//! The Essence quest window: the `NewQuestData` start conditions
//! (`Quest.addNewQuestConditions`), `Player.sendQuestList`, the
//! `serverpackets/quest` builders over a player's quest states, and the
//! `clientpackets/quest` requests.

use commons::network::PacketReader;
use commons::util::now_millis;

use super::QuestCtx;
use crate::game_loop::helpers::{self, send_to_client, send_to_player};
use crate::model::Player;
use crate::model::components::social::Quests;
use crate::model::quest::dialog_type;
use crate::network::server_packets;
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;

/// Whether `player` completed the quest registered as `quest_id`.
fn completed_quest(world: &World, player: i32, quest_id: i32) -> bool {
    let Some(script) = world.quests.by_id(quest_id) else {
        return false;
    };
    world
        .objects
        .get_component::<Quests>(&player)
        .and_then(|q| q.0.get(script.name()))
        .is_some_and(|qs| qs.is_completed())
}

/// `Quest.canStartQuest` over the conditions `addNewQuestConditions` adds
/// from the quest's `NewQuestData` entry; a quest without one has none.
///
/// The class list, then one check per *registered* pre-quest: completed, or,
/// with `oneOfPreQuests`, any of the list completed
/// (`hasAnyCompletedQuestStates`). The level range is only added inside the
/// pre-quest branch, so a quest without pre-quests takes any level. Java
/// tests registration while the quest itself is being constructed, so a
/// pre-quest loaded after it is skipped; this tests it against the whole
/// registry.
pub(crate) fn can_start_quest(world: &World, player: i32, quest_id: i32) -> bool {
    let Some(quest) = world.data.new_quests.get(quest_id) else {
        return true;
    };
    let cond = &quest.conditions;
    let Some(p) = world.objects.get_component::<Player>(&player) else {
        return false;
    };
    if !cond.allowed_class_ids.is_empty() && !cond.allowed_class_ids.contains(&p.class_id) {
        return false;
    }
    if cond.previous_quest_ids.is_empty() {
        return true;
    }
    for &pre in &cond.previous_quest_ids {
        if world.quests.by_id(pre).is_none() {
            continue;
        }
        let met = if cond.one_of_pre_quests {
            cond.previous_quest_ids
                .iter()
                .any(|&id| completed_quest(world, player, id))
        } else {
            completed_quest(world, player, pre)
        };
        if !met {
            return false;
        }
    }
    p.level >= cond.min_level && p.level <= cond.max_level
}

/// `(id, state)` of every quest state whose quest is registered, by id.
fn quest_states(world: &World, player: i32) -> Vec<(i32, &crate::model::quest::QuestState)> {
    let Some(quests) = world.objects.get_component::<Quests>(&player) else {
        return Vec::new();
    };
    let mut v: Vec<_> = quests
        .0
        .iter()
        .filter_map(|(name, qs)| Some((world.quests.quest_id(name)?, qs)))
        .collect();
    v.sort_by_key(|&(id, _)| id);
    v
}

/// `new ExQuestUI(player)`: every quest state, then the started count.
pub(crate) fn quest_ui(world: &World, player: i32) -> Vec<u8> {
    let states = quest_states(world, player);
    let entries: Vec<(i32, i32, u8)> = states
        .iter()
        .map(|&(id, qs)| (id, qs.count(), qs.state))
        .collect();
    let active = states.iter().filter(|(_, qs)| qs.is_started()).count() as i32;
    server_packets::ex_quest_ui(&entries, active)
}

/// `new ExQuestNotificationAll(player)`: `getAllActiveQuests`, the started
/// quests with an id above 1.
pub(crate) fn quest_notification_all(world: &World, player: i32) -> Vec<u8> {
    let entries: Vec<(i32, i32)> = quest_states(world, player)
        .into_iter()
        .filter(|&(id, qs)| qs.is_started() && id > 1)
        .map(|(id, qs)| (id, qs.count()))
        .collect();
    server_packets::ex_quest_notification_all(&entries)
}

/// `new ExQuestAcceptableList(player)`: the registered `NewQuestData` quests
/// the player can start that are new, or not started and past their restart
/// time.
pub(crate) fn quest_acceptable_list(world: &World, player: i32) -> Vec<u8> {
    let now = now_millis();
    let quests = world.objects.get_component::<Quests>(&player);
    let ids: Vec<i32> = world
        .data
        .new_quests
        .quests()
        .iter()
        .filter_map(|nq| {
            let script = world.quests.by_id(nq.id)?;
            if !can_start_quest(world, player, nq.id) {
                return None;
            }
            match quests.and_then(|q| q.0.get(script.name())) {
                None => Some(nq.id),
                Some(qs) if !qs.is_started() && qs.is_now_available(now) => Some(nq.id),
                Some(_) => None,
            }
        })
        .collect();
    server_packets::ex_quest_acceptable_list(&ids)
}

/// `Player.sendQuestList`: `ExQuestNotificationAll`, then an accept dialog
/// for the first quest in file order whose type isn't 2, that the player has
/// no state for, can start, and that isn't `specificStart`. Enter world and
/// a level gained call it while the tutorial is on.
pub(crate) fn send_quest_list(world: &World, player: i32) {
    send_to_player(world, player, quest_notification_all(world, player));
    let quests = world.objects.get_component::<Quests>(&player);
    let first = world.data.new_quests.quests().iter().find(|nq| {
        nq.quest_type != 2
            && world.quests.by_id(nq.id).is_some_and(|script| {
                quests.is_none_or(|q| !q.0.contains_key(script.name()))
                    && can_start_quest(world, player, nq.id)
                    && !nq.conditions.specific_start
            })
    });
    if let Some(nq) = first {
        send_to_player(
            world,
            player,
            server_packets::ex_quest_dialog(nq.id, dialog_type::ACCEPT),
        );
    }
}

/// The delayed half of `sendAcceptDialog` / `sendEndDialog`.
pub(crate) fn send_quest_dialog(world: &World, player: i32, quest_id: i32, dialog_type: i32) {
    send_to_player(
        world,
        player,
        server_packets::ex_quest_dialog(quest_id, dialog_type),
    );
}

/// `ThreadPool.schedule(() -> sendPacket(new ExQuestDialog(...)), 2000)`.
pub(crate) fn schedule_quest_dialog(
    world: &mut World,
    player: i32,
    quest_id: i32,
    dialog_type: i32,
) {
    world.scheduler.schedule(
        world.tick + ms_to_ticks(2000),
        ScheduledTask::QuestDialog {
            player,
            quest_id,
            dialog_type,
        },
    );
}

// ---------------------------------------------------------------------------
// Client requests
// ---------------------------------------------------------------------------

/// `isTeleporting() || isCastingTeleportSkill()`: the quest window's
/// teleport and complete buttons are ignored mid-trip.
fn teleport_busy(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.teleporting)
        || crate::game_loop::space::teleport_list::is_casting_teleport_skill(world, oid)
}

fn read_quest_id(body: &[u8]) -> Option<i32> {
    PacketReader::new(body).read_i32()
}

/// `quest.notifyEvent(event, null, player)`.
fn notify_event(world: &mut World, client_id: u32, player: i32, quest_id: i32, event: &str) {
    let Some(script) = world.quests.by_id(quest_id) else {
        return;
    };
    super::dispatch::process_quest_event(world, client_id, player, 0, script.name(), event);
}

/// `RequestExTeleportUI` (0xD0:0x259).
pub(crate) fn handle_teleport_ui(world: &World, client_id: u32) {
    if world.player_oid(client_id).is_none() {
        return;
    }
    send_to_client(world, client_id, server_packets::ex_teleport_ui());
}

/// `RequestExQuestTeleport` (0xD0:0x26C): the window's teleport button.
pub(crate) fn handle_quest_teleport(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(quest_id) = read_quest_id(body) else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if teleport_busy(world, player) {
        return;
    }
    if crate::game_loop::character::prison::refuse_prisoner(world, client_id, player) {
        return;
    }
    notify_event(world, client_id, player, quest_id, "TELEPORT");
}

/// `RequestExQuestAccept` (0xD0:0x26D): a declined dialog is dropped.
pub(crate) fn handle_quest_accept(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(quest_id), Some(accepted)) = (r.read_i32(), r.read_u8()) else {
        return;
    };
    if accepted == 0 {
        return;
    }
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    notify_event(world, client_id, player, quest_id, "ACCEPT");
}

/// `RequestExQuestCancel` (0xD0:0x26E): an unfinished quest is dropped as
/// repeatable, then the window is refreshed and `onQuestAborted` runs.
pub(crate) fn handle_quest_cancel(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(quest_id) = read_quest_id(body) else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(script) = world.quests.by_id(quest_id) else {
        return;
    };
    let mut ctx = QuestCtx::new(world, client_id, player, 0, script.clone());
    if !ctx.has_qs() || ctx.is_completed() {
        return;
    }
    ctx.exit_quest(true, false);
    send_to_client(ctx.world, client_id, quest_ui(ctx.world, player));
    send_to_client(
        ctx.world,
        client_id,
        quest_notification_all(ctx.world, player),
    );
    script.on_quest_aborted(&mut ctx);
}

/// `RequestExQuestComplete` (0xD0:0x26F): the window's complete button.
pub(crate) fn handle_quest_complete(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(quest_id) = read_quest_id(body) else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if teleport_busy(world, player) {
        return;
    }
    notify_event(world, client_id, player, quest_id, "COMPLETE");
}

/// `RequestExQuestNotificationAll` (0xD0:0x270), `RequestExQuestUI`
/// (0xD0:0x271) and `RequestExQuestAcceptableList` (0xD0:0x272).
pub(crate) fn handle_quest_list_request(
    world: &World,
    client_id: u32,
    list: fn(&World, i32) -> Vec<u8>,
) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    helpers::send_to_client(world, client_id, list(world, player));
}
