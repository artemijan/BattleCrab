//! `instances/DreamDungeon`: the Dream Priestess (34304) and the dungeons
//! she sends a party into at random, Gustav's Manor (221), Benedict's
//! Monastery (222), Ventus' Temple (223) and Draconid Fortress (224). Each
//! dungeon's boss may open the Cat Guild's Lair, a second run inside the
//! same instance on the spawns of template 999999.
//!
//! This module holds the priestess and what the dungeons share.
//!
//! # Java quirks kept
//!
//! - The priestess's minimum level (76) only gates her quest-window talk; her
//!   page and its enter button don't check it, the member check below does.
//! - A player still let into a dream dungeon is sent back into it, whatever
//!   the party.
//! - Outside a command channel, the first click shows the party page; its
//!   `party_confirm` button goes on. Any second word does.
//! - Only the party leader gets in; anyone else gets the "no requirements"
//!   page with no message. The channel limit compares the party's size with
//!   10, so it never stops anyone.
//! - A member under level 76 is named to the leader and to that member; a
//!   member's re-entry or instance check is only told to that member. The
//!   check goes over the four dungeons in order and stops at the first
//!   dungeon's penalty or at being in or let into any instance.
//! - The world-count check is `>` the template's limit (the entry's own
//!   check is `>=`).
//! - A GM alone skips the party checks and only has their own instance
//!   status checked. A GM's second word that isn't a number fails the event.
//! - A GM's Cat Guild's Lair (`999999`) enters Draconid Fortress and starts
//!   the lair five seconds later whether or not the entry worked; it
//!   does nothing then if the GM isn't in an instance.
//! - Every dungeon has its status set to 0 when created, which tells its
//!   listeners nothing.

pub(crate) mod benedicts_monastery;
pub(crate) mod cat_guilds_lair;
pub(crate) mod draconid_fortress;
pub(crate) mod gustavs_manor;
pub(crate) mod ventus_temple;

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::{SmParam, sm_ids};
use crate::world::World;

pub(crate) const GUSTAVS_MANOR: i32 = 221;
pub(crate) const BENEDICTS_MONASTERY: i32 = 222;
pub(crate) const VENTUS_TEMPLE: i32 = 223;
pub(crate) const DRACONID_FORTRESS: i32 = 224;
/// `DreamPriestess.INSTANCE_IDS`, in order.
pub(crate) const DREAM_IDS: [i32; 4] = [
    GUSTAVS_MANOR,
    BENEDICTS_MONASTERY,
    VENTUS_TEMPLE,
    DRACONID_FORTRESS,
];

/// `ExShowScreenMessage.TOP_CENTER`.
const TOP_CENTER: i32 = 2;
/// `ExShowScreenMessage.BOTTOM_RIGHT`.
const BOTTOM_RIGHT: i32 = 8;
/// `NpcStringId.DREAM_WATCHER`, the title of the monsters counted.
pub(crate) const DREAM_WATCHER: i32 = 1804448;
/// `NpcStringId.DREAM_WATCHER_S_DEATH_1_4` to `_3_4` (the manor and the
/// lair).
pub(crate) const DREAM_WATCHER_DEATHS: [i32; 3] = [1804399, 1804400, 1804401];
/// `DREAM_WATCHER_S_DEATH_1_4_2` to `_3_4_2` (the monastery and the temple).
pub(crate) const DREAM_WATCHER_DEATHS_2: [i32; 3] = [1804407, 1804408, 1804409];
/// `DREAM_WATCHER_S_DEATH_1_4_4` to `_3_4_4` (the fortress).
pub(crate) const DREAM_WATCHER_DEATHS_4: [i32; 3] = [1804430, 1804431, 1804432];
pub(crate) const DREAM_WATCHER_COUNTER: &str = "DREAM_WATCHER_COUNTER";

/// `player.getInstanceWorld()` when its template is one of `templates`, else 0.
pub(crate) fn instance_in(world: &World, oid: i32, templates: &[i32]) -> i32 {
    let instance = crate::game_loop::helpers::instance_of(world, oid);
    let found = world
        .instances
        .get(instance)
        .is_some_and(|i| templates.contains(&i.template_id));
    if found { instance } else { 0 }
}

/// `instance.broadcastPacket(new ExShowScreenMessage(id, TOP_CENTER, 10000,
/// true))`.
pub(crate) fn screen(ctx: &QuestCtx, instance: i32, npc_string: i32) {
    ctx.instance_screen_message_npc_string(instance, npc_string, TOP_CENTER, 10_000, true);
}

/// `npc.getSpawn().stopRespawn()` for each.
pub(crate) fn stop_respawns(world: &mut World, npcs: &[i32]) {
    for &npc in npcs {
        crate::game_loop::space::instances::stop_respawn(world, npc);
    }
}

/// `instance.spawnGroup(name).forEach(n -> n.getSpawn().stopRespawn())`.
pub(crate) fn spawn_once(ctx: &mut QuestCtx, instance: i32, group: &str) -> Vec<i32> {
    let npcs = ctx.spawn_instance_group(instance, group);
    stop_respawns(ctx.world, &npcs);
    npcs
}

/// Whether `npc` came from the instance group `group` (any case).
pub(crate) fn is_of_group(world: &World, npc: i32, group: &str) -> bool {
    crate::game_loop::space::instances::group_name_of(world, npc)
        .is_some_and(|g| g.eq_ignore_ascii_case(group))
}

/// `Collections.shuffle` on the world's rolls.
pub(crate) fn shuffle(world: &World, list: &mut [i32]) {
    for i in (1..list.len()).rev() {
        let j = world.roll(i as i32 + 1) as usize;
        list.swap(i, j);
    }
}

/// The dungeon's group of monsters came up empty: every player's re-entry
/// penalty for `template` is lifted and the instance destroyed.
pub(crate) fn give_up(ctx: &mut QuestCtx, instance: i32, template: i32) {
    for player in ctx.instance_players(instance) {
        crate::game_loop::space::instances::delete_instance_time(ctx.world, player, template);
    }
    crate::game_loop::space::instances::destroy(ctx.world, instance);
}

const FIRST_STRING_TIMER: &str = "FIRST_STRING_TIMER";

/// Status 0's delayed opening line (`ThreadPool.schedule` kept in the
/// `FIRST_STRING_TIMER` parameter), as the timer event `FIRST_STRING <id>`.
pub(crate) fn schedule_first_string(ctx: &mut QuestCtx, instance: i32, ms: u64) {
    ctx.add_timer(&format!("FIRST_STRING {instance}"), ms, 0, 0);
    ctx.set_instance_param(instance, FIRST_STRING_TIMER, 1);
}

/// `getScheduleMessageAndMakeAction`: a line not yet shown (no timer, or
/// one still pending, which is cancelled) is shown now as `line`.
pub(crate) fn first_string_or_now(ctx: &mut QuestCtx, instance: i32, line: i32) {
    let event = format!("FIRST_STRING {instance}");
    let scheduled = ctx.instance_param(instance, FIRST_STRING_TIMER) != 0;
    if !scheduled || ctx.has_timer(&event, 0, 0) {
        ctx.cancel_timer(&event, 0, 0);
        screen(ctx, instance, line);
    }
    ctx.set_instance_param(instance, FIRST_STRING_TIMER, 0);
}

/// `npc.setTitleString(DREAM_WATCHER); npc.broadcastInfo()`.
pub(crate) fn make_dream_watcher(ctx: &mut QuestCtx, npc: i32) {
    if let Some(n) = ctx
        .world
        .objects
        .get_component_mut::<crate::model::npc::Npc>(&npc)
    {
        n.title_string = Some(DREAM_WATCHER);
    }
    ctx.npc_broadcast_info(npc);
}

/// The kill of a stage's monster: the stage ends when none is left alive or
/// at the fourth Dream Watcher, the first three of which are announced.
pub(crate) fn dream_watcher_killed(
    ctx: &mut QuestCtx,
    instance: i32,
    monsters: &[i32],
    deaths: &[i32; 3],
    next_status: i32,
) {
    if monsters
        .iter()
        .all(|&id| ctx.instance_alive_npcs(instance, id).is_empty())
    {
        ctx.set_instance_status(instance, next_status);
        return;
    }
    let watcher = ctx
        .world
        .objects
        .get_component::<crate::model::npc::Npc>(&ctx.npc)
        .is_some_and(|n| n.title_string == Some(DREAM_WATCHER));
    if !watcher {
        return;
    }
    let count = ctx.instance_param(instance, DREAM_WATCHER_COUNTER) + 1;
    ctx.set_instance_param(instance, DREAM_WATCHER_COUNTER, count);
    match count {
        1..=3 => ctx.instance_screen_message_npc_string(
            instance,
            deaths[count as usize - 1],
            BOTTOM_RIGHT,
            10_000,
            false,
        ),
        4 => ctx.set_instance_status(instance, next_status),
        _ => {}
    }
}

const DREAM_PRIESTESS: i32 = 34304;

/// `checkInstanceStatus`: whether `player` is held back, told why.
fn held_back(world: &mut World, player: i32) -> bool {
    let name = crate::game_loop::helpers::player_name_or_empty(world, player);
    let now = commons::util::now_millis();
    for id in DREAM_IDS {
        let msg = if now < crate::game_loop::space::instances::instance_time(world, player, id) {
            sm_ids::C1_CANNOT_ENTER_YET
        } else if crate::game_loop::helpers::instance_of(world, player) != 0
            || world.instances.allowed_instance_of(player).is_some()
        {
            sm_ids::YOU_CANNOT_ENTER_AS_C1_IS_IN_ANOTHER_INSTANCE_ZONE
        } else {
            continue;
        };
        crate::game_loop::helpers::send_sm_to_player(world, player, msg, &[SmParam::Text(name)]);
        return true;
    }
    false
}

/// `checkRequirementsForEnter`: who goes in, or `None` (the "no
/// requirements" page).
fn who_enters(ctx: &mut QuestCtx) -> Option<Vec<i32>> {
    let requestor = ctx.player;
    let Some(members) = ctx.party_members() else {
        return (!held_back(ctx.world, requestor)).then(|| vec![requestor]);
    };
    if members.first() != Some(&requestor) {
        return None;
    }
    if members.len() < 2 {
        ctx.send_sm(sm_ids::YOU_ARE_NOT_IN_A_PARTY_SO_YOU_CANNOT_ENTER);
        return None;
    }
    if ctx.command_channel().is_some() && members.len() > 10 {
        ctx.send_sm(sm_ids::YOU_CANNOT_ENTER_DUE_TO_THE_PARTY_HAVING_EXCEEDED_THE_LIMIT);
        return None;
    }
    for &member in &members {
        if crate::game_loop::helpers::level_of(ctx.world, member).unwrap_or(0) < 76 {
            let name = crate::game_loop::helpers::player_name_or_empty(ctx.world, member);
            for to in [requestor, member] {
                crate::game_loop::helpers::send_sm_to_player(
                    ctx.world,
                    to,
                    sm_ids::C1_S_LEVEL_DOES_NOT_CORRESPOND_TO_THE_REQUIREMENTS_FOR_ENTRY,
                    &[SmParam::Text(name.clone())],
                );
            }
            return None;
        }
        if held_back(ctx.world, member) {
            return None;
        }
    }
    let mut all = vec![requestor];
    all.extend(members.into_iter().filter(|&m| m != requestor));
    Some(all)
}

/// `instances/DreamDungeon/DreamPriestess/DreamPriestess`.
pub struct DreamPriestess;

impl DreamPriestess {
    fn enter(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let player = ctx.player;
        if let Some(current) = ctx.world.instances.allowed_instance_of(player)
            && let Some(template) = ctx.world.instances.get(current).map(|i| i.template_id)
            && DREAM_IDS.contains(&template)
        {
            ctx.enter_instance_of(player, template);
            return None;
        }
        let gm = crate::game_loop::helpers::is_gm(ctx.world, player);
        let words: Vec<&str> = event.split(' ').filter(|w| !w.is_empty()).collect();
        let dungeon = if gm {
            let Some(word) = words.get(1) else {
                return Some(format!("{DREAM_PRIESTESS}-gm.htm"));
            };
            let Ok(id) = word.parse::<i32>() else {
                return None;
            };
            if id == 999999 {
                ctx.enter_instance_of(player, DRACONID_FORTRESS);
                ctx.add_timer("START_CAT_LAIR", 5000, 0, player);
                return None;
            }
            if !DREAM_IDS.contains(&id) {
                crate::game_loop::helpers::send_message_to_player(
                    ctx.world,
                    player,
                    "Wrong instance ID",
                );
                return Some(format!("{DREAM_PRIESTESS}-gm.htm"));
            }
            id
        } else {
            DREAM_IDS[ctx.world.roll(DREAM_IDS.len() as i32) as usize]
        };
        if !ctx.is_in_party() && !gm {
            return Some(format!("{DREAM_PRIESTESS}-noreq.htm"));
        }
        if ctx.command_channel().is_none() && words.len() == 1 {
            return Some(format!("{DREAM_PRIESTESS}-02.htm"));
        }
        let Some(members) = who_enters(ctx) else {
            return Some(format!("{DREAM_PRIESTESS}-noreq.htm"));
        };
        let max_worlds = ctx
            .world
            .data
            .instance_templates
            .get(dungeon)
            .map_or(-1, |t| t.max_worlds);
        if ctx.world.instances.world_count(dungeon) as i64 > i64::from(max_worlds) {
            ctx.send_sm(
                sm_ids::THE_MAXIMUM_NUMBER_OF_INSTANCE_ZONES_HAS_BEEN_EXCEEDED_YOU_CANNOT_ENTER,
            );
            return Some(format!("{DREAM_PRIESTESS}-noreq.htm"));
        }
        for member in members {
            ctx.enter_instance_of(member, dungeon);
        }
        None
    }
}

impl QuestScript for DreamPriestess {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "DreamPriestess"
    }
    fn html_dir(&self) -> &'static str {
        "instances/DreamDungeon/DreamPriestess"
    }
    fn start_npcs(&self) -> &[i32] {
        &[DREAM_PRIESTESS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[DREAM_PRIESTESS]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[DREAM_PRIESTESS]
    }
    fn instance_template_ids(&self) -> &[i32] {
        &DREAM_IDS
    }
    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (crate::game_loop::helpers::level_of(ctx.world, ctx.player).unwrap_or(0) < 76)
            .then(|| format!("{DREAM_PRIESTESS}-noreq.htm"))
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{DREAM_PRIESTESS}.htm"))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if ctx.npc_id != DREAM_PRIESTESS || ctx.player == 0 {
            return None;
        }
        if event.starts_with("enter_dream_dungeon") {
            self.enter(ctx, event)
        } else if event.eq_ignore_ascii_case("back") {
            Some(format!("{DREAM_PRIESTESS}.htm"))
        } else if event.eq_ignore_ascii_case("gm_dream_dungeon_reset")
            && crate::game_loop::helpers::is_gm(ctx.world, ctx.player)
        {
            for id in DREAM_IDS {
                crate::game_loop::space::instances::delete_instance_time(ctx.world, ctx.player, id);
            }
            Some(format!("{DREAM_PRIESTESS}-gm.htm"))
        } else {
            None
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if event == "START_CAT_LAIR" {
            cat_guilds_lair::start_cat_lair_instance(ctx, ctx.player);
        }
    }

    fn on_instance_created(&self, ctx: &mut QuestCtx, instance_id: i32) {
        ctx.set_instance_status(instance_id, 0);
    }
}
