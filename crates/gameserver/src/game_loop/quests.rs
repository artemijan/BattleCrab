#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DamageReturn {
    Terminate,
    Override(f64),
}

pub type TimerAction = (&'static str, fn(&mut QuestCtx));

/// Scripts are stateless: everything they touch goes through the `QuestCtx`.
/// `id() > 0` is a real quest (quest window, DB rows); `id() <= 0` is a utility
/// script.
pub trait QuestScript: Send + Sync {
    fn id(&self) -> i32;
    /// Key in the registry, the database and bypasses.
    fn name(&self) -> &'static str;
    fn html_dir(&self) -> &'static str;
    fn npc_string_id(&self) -> i32 {
        dispatch::quest_name_npc_string_id(self.id())
    }
    fn start_npcs(&self) -> &[i32];
    fn talk_npcs(&self) -> &[i32];
    fn kill_npcs(&self) -> &[i32] {
        &[]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[]
    }
    fn npc_hate_npcs(&self) -> &[i32] {
        &[]
    }
    fn summon_spawn_npcs(&self) -> &[i32] {
        &[]
    }
    fn aggro_enter_npcs(&self) -> &[i32] {
        &[]
    }

    fn spell_finished_npcs(&self) -> &[i32] {
        &[]
    }

    fn skill_see_npcs(&self) -> &[i32] {
        &[]
    }

    fn creature_see_npcs(&self) -> &[i32] {
        &[]
    }
    /// Clicking these NPCs runs `on_first_talk` instead of showing the default
    /// chat window.
    fn first_talk_npcs(&self) -> &[i32] {
        &[]
    }
    /// Lets a utility script (id <= 0) run `on_talk` from the bare `Quest`
    /// bypass.
    fn bare_talk(&self) -> bool {
        false
    }
    fn quest_items(&self) -> &[i32] {
        &[]
    }
    /// `Some` is the page shown instead of `on_talk` while the player can't
    /// take the quest.
    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.refusal(self.start_rules())
    }
    fn start_rules(&self) -> &[StartRule] {
        &[]
    }
    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        debug_assert!(
            !self.talk_pages().is_empty(),
            "{}: nothing to say",
            self.name()
        );
        ctx.talk_and_do(self.talk_pages(), self.talk_steps())
    }
    fn talk_pages(&self) -> &[TalkPage] {
        &[]
    }
    fn talk_steps(&self) -> &[TalkSteps] {
        &[]
    }
    /// `None` sends nothing.
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let _ = ctx;
        None
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        ctx.press(self.buttons(), event)
    }
    fn buttons(&self) -> &[Button] {
        &[]
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    fn on_attack(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    /// No player is involved: `ctx.player` and `ctx.client_id` are 0, so ctx
    /// methods that touch the player must not be called.
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    fn timer_actions(&self) -> &[TimerAction] {
        &[]
    }
    fn on_timer(&self, ctx: &mut QuestCtx, name: &str) {
        ctx.run_timer_action(self.timer_actions(), name);
    }
    /// `ctx.npc` and `ctx.player` are the timer's; either may be 0.
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        ctx.run_timer_action(self.timer_actions(), event);
    }
    fn trap_npcs(&self) -> &[i32] {
        &[]
    }
    fn on_trap_triggered(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    fn move_finished_npcs(&self) -> &[i32] {
        &[]
    }
    /// No player is involved.
    fn on_move_finished(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    fn node_arrived_npcs(&self) -> &[i32] {
        &[]
    }
    /// No player is involved.
    fn on_node_arrived(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    fn route_finished_npcs(&self) -> &[i32] {
        &[]
    }
    /// No player is involved.
    fn on_route_finished(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    fn menu_select_npcs(&self) -> &[i32] {
        &[]
    }
    fn on_menu_select(&self, ctx: &mut QuestCtx, ask: i32, reply: i32) {
        let _ = (ctx, ask, reply);
    }
    fn enter_zone_ids(&self) -> &[i32] {
        &[]
    }
    fn exit_zone_ids(&self) -> &[i32] {
        &[]
    }
    /// Off by default: NPC zone revalidation runs only for the zones of scripts
    /// that return true.
    fn zone_hears_npcs(&self) -> bool {
        false
    }
    /// `ctx.player` is the creature when it is a player, else 0; `ctx.npc` is
    /// 0.
    fn on_enter_zone(&self, ctx: &mut QuestCtx, creature: i32, zone_id: i32) {
        let _ = (ctx, creature, zone_id);
    }
    fn on_exit_zone(&self, ctx: &mut QuestCtx, creature: i32, zone_id: i32) {
        let _ = (ctx, creature, zone_id);
    }
    fn creature_death_npcs(&self) -> &[i32] {
        &[]
    }
    /// `ctx.npc` is the dead NPC, `ctx.player` the killer when that is a
    /// player, else 0.
    fn on_creature_death(&self, ctx: &mut QuestCtx, killer: i32) {
        let _ = (ctx, killer);
    }
    fn damage_received_npcs(&self) -> &[i32] {
        &[]
    }
    /// `ctx.npc` is the victim, `ctx.player` the attacker when that is a
    /// player, else 0.
    fn on_damage_received(
        &self,
        ctx: &mut QuestCtx,
        attacker: i32,
        damage: f64,
        skill: bool,
    ) -> Option<DamageReturn> {
        let _ = attacker;
        let (npc, player) = (ctx.npc, ctx.player);
        if self.keeps_threat() && player != 0 {
            // Capped so that a thousandfold of it still fits in an i32.
            let damage = damage.min(1_000_000.0).to_i32();
            boss_threat::on_boss_damage(ctx.world, npc, player, damage, !skill);
        }
        None
    }
    fn keeps_threat(&self) -> bool {
        false
    }
    fn on_instance_enter(&self, ctx: &mut QuestCtx, instance_id: i32, first_enter: bool) {
        let _ = (ctx, instance_id, first_enter);
    }
    fn on_instance_leave(&self, ctx: &mut QuestCtx, instance_id: i32) {
        let _ = (ctx, instance_id);
    }
    fn instance_templates(&self) -> &[i32] {
        &[]
    }
    /// `false` makes the aggro scan skip the in-context player this time.
    fn on_npc_hate(&self, ctx: &mut QuestCtx) -> bool {
        let _ = ctx;
        true
    }

    /// The in-context NPC is the summon, the player its owner.
    fn on_summon_spawn(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }

    fn on_aggro_range_enter(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }

    fn on_spell_finished(&self, ctx: &mut QuestCtx, skill_id: i32) {
        let _ = (ctx, skill_id);
    }

    /// Fires for a player's cast within 1000 of this NPC.
    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32, skill_level: i32, targets: &[i32]) {
        let _ = (ctx, skill_id, skill_level, targets);
    }

    /// `ctx.player` is the creature when it is a player, else 0.
    fn on_creature_see(&self, ctx: &mut QuestCtx, creature: i32) {
        let _ = (ctx, creature);
    }
    fn handles_global_events(&self) -> bool {
        false
    }
    fn handles_olympiad_results(&self) -> bool {
        false
    }
    /// Once per participant with a client, winner first; `None` is a tie.
    fn on_olympiad_match_result(&self, ctx: &mut QuestCtx, won: Option<bool>) {
        let _ = (ctx, won);
    }
    fn handles_ceremony_results(&self) -> bool {
        false
    }
    fn on_ceremony_match_result(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    fn on_login(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    /// Mark ids are shared by all scripts.
    fn on_tutorial_mark(&self, ctx: &mut QuestCtx, mark_id: i32) {
        let _ = (ctx, mark_id);
    }
    fn on_item_pickup(&self, ctx: &mut QuestCtx, item_id: i32) {
        let _ = (ctx, item_id);
    }
    fn on_item_improved(&self, ctx: &mut QuestCtx, item_id: i32) {
        let _ = (ctx, item_id);
    }
    /// Only for `item_create_items`. Alchemy fires it at every craft; other new
    /// instances fire it at the end of the tick.
    fn on_item_create(&self, ctx: &mut QuestCtx, item_id: i32) {
        let _ = (ctx, item_id);
    }
    fn item_create_items(&self) -> &[i32] {
        &[]
    }
    /// Fires at the end of the tick, whatever path brought the item in.
    fn on_item_add(&self, ctx: &mut QuestCtx, item_id: i32) {
        let _ = (ctx, item_id);
    }
    fn item_add_items(&self) -> &[i32] {
        &[]
    }
    fn on_monster_kill(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    fn on_agathion(&self, ctx: &mut QuestCtx, agathion_id: i32, summoned: bool) {
        let _ = (ctx, agathion_id, summoned);
    }
    fn on_world_chat(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    fn on_social_action(&self, ctx: &mut QuestCtx, action_id: i32) {
        let _ = (ctx, action_id);
    }
    fn on_ability_points_changed(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    fn on_castle_siege_finish(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    fn on_fishing(&self, ctx: &mut QuestCtx, win: bool) {
        let _ = (ctx, win);
    }
    fn item_talk_items(&self) -> &[i32] {
        &[]
    }
    fn on_item_talk(&self, ctx: &mut QuestCtx, item_id: i32) -> Option<String> {
        let _ = (ctx, item_id);
        None
    }
    fn on_level_changed(&self, ctx: &mut QuestCtx, old_level: i32, new_level: i32) {
        let _ = (ctx, old_level, new_level);
    }
    fn on_call_to_change_class(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    fn on_change_to_awakened_class(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    /// Called after the quest has already been exited.
    fn on_quest_aborted(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    fn on_player_bypass(&self, ctx: &mut QuestCtx, command: &str) {
        let _ = (ctx, command);
    }
    /// Kill counters as (id, `is_npc_string`, count); sent after every kill of a
    /// registered monster while non-empty.
    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        let _ = ctx;
        Vec::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuestType {
    OneTime,
    Repeatable,
    /// Finished for today: the state stays `COMPLETED` until the next 06:30.
    Daily,
}

pub(crate) fn npc_listeners(s: &dyn QuestScript) -> [(&'static str, &[i32]); 19] {
    [
        ("ON_NPC_QUEST_START", s.start_npcs()),
        ("ON_NPC_TALK", s.talk_npcs()),
        ("ON_NPC_FIRST_TALK", s.first_talk_npcs()),
        ("ON_ATTACKABLE_KILL", s.kill_npcs()),
        ("ON_ATTACKABLE_ATTACK", s.attack_npcs()),
        ("ON_NPC_SPAWN", s.spawn_npcs()),
        ("ON_NPC_SKILL_SEE", s.skill_see_npcs()),
        ("ON_NPC_SKILL_FINISHED", s.spell_finished_npcs()),
        ("ON_ATTACKABLE_AGGRO_RANGE_ENTER", s.aggro_enter_npcs()),
        ("ON_NPC_HATE", s.npc_hate_npcs()),
        ("ON_PLAYER_SUMMON_SPAWN", s.summon_spawn_npcs()),
        ("ON_CREATURE_SEE", s.creature_see_npcs()),
        ("ON_TRAP_ACTION", s.trap_npcs()),
        ("ON_NPC_MOVE_FINISHED", s.move_finished_npcs()),
        ("ON_NPC_MOVE_NODE_ARRIVED", s.node_arrived_npcs()),
        ("ON_NPC_MOVE_ROUTE_FINISHED", s.route_finished_npcs()),
        ("ON_NPC_MENU_SELECT", s.menu_select_npcs()),
        ("ON_CREATURE_DEATH", s.creature_death_npcs()),
        ("ON_CREATURE_DAMAGE_RECEIVED", s.damage_received_npcs()),
    ]
}

/// The `//quest_info` hook order where it differs from [`npc_listeners`]. Keyed
/// by html directory and name, since names alone are not unique.
pub(crate) fn java_listener_order(html_dir: &str, name: &str) -> Option<&'static [&'static str]> {
    use listener_order::JAVA_LISTENER_ORDER as TABLE;
    let key = format!("{html_dir}/{name}");
    TABLE
        .binary_search_by(|(k, _)| (*k).cmp(key.as_str()))
        .ok()
        .map(|i| TABLE[i].1)
}

mod ctx;
mod ctx_ai;
mod ctx_instance;
pub(crate) mod ctx_items;
mod ctx_npc;
mod ctx_player;
mod ctx_ui;
pub(crate) mod dispatch;
mod listener_order;
mod registry;
mod render;
pub(crate) mod tables;
pub(crate) mod timers;

use crate::game_loop::npc::bosses::boss_threat;
use commons::number::ToNumber;
pub(crate) use ctx::{QuestCtx, add_quest_exp_and_sp};
pub(crate) use dispatch::{
    drain_item_events, handle_creature_see_sweep, handle_quest_timer, handle_request_quest_abort,
    handle_request_quest_list, handle_tutorial_bypass, notify_ability_points_changed,
    notify_agathion, notify_aggro_range_enter, notify_attack, notify_castle_siege_finish,
    notify_first_talk, notify_fishing, notify_item_create, notify_item_improved,
    notify_item_pickup, notify_kill, notify_login, notify_monster_kill,
    notify_olympiad_match_result, notify_skill_see, notify_social_action, notify_spawn,
    notify_spell_finished, notify_tutorial_mark, notify_world_chat, process_page_event,
    process_script_event, quest_link, send_npc_log_list,
};
pub(crate) use registry::QuestRegistry;
use render::{load_quest_html, no_quest_html, send_no_quest_html, show_result};
use tables::{Button, StartRule, TalkPage, TalkSteps};
