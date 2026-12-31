//! The quest engine — the Rust counterpart of Java's script framework
//! (`Quest`/`AbstractScript` dispatch, the `QuestLink` bypass handler,
//! `QuestManager`). Scripts are compiled-in trait objects (see
//! `crate::scripts`) registered once at boot in a `QuestRegistry`; the
//! per-player progress they mutate is the `Quests` component
//! (`model/quest.rs`), mirrored row-per-var to `character_quests`.
//!
//! Borrow shape: the registry lives behind `World.quests: Arc<…>` (the
//! `World.geo` pattern) — entry points clone the script handle out of it,
//! then build a `QuestCtx` around `&mut World` and hand that to the
//! script. Scripts are stateless; all state flows through the ctx.

/// Java `DamageReturn`, as an `ON_CREATURE_DAMAGE_RECEIVED` listener answers
/// `Creature.reduceCurrentHp`: `terminate` drops the hit before the cap, the
/// HP cut and the damage message; `override` replaces the amount.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DamageReturn {
    Terminate,
    Override(f64),
}

/// A timer's name and what happens when it fires.
pub type TimerAction = (&'static str, fn(&mut QuestCtx));

/// One compiled-in script (Java: a `Quest` subclass). Implementations are
/// stateless — everything they touch goes through the `QuestCtx`. `id() >
/// 0` = a real quest (QuestList/quest window/DB rows); `id() <= 0` = a
/// utility script (dialog-only, e.g. `ClanMaster`).
pub trait QuestScript: Send + Sync {
    fn id(&self) -> i32;
    /// Registry/DB/bypass key (Java: the class simple name).
    fn name(&self) -> &'static str;
    /// Directory under `data/scripts/` holding this script's htmls
    /// (Java `Quest.getPath()`).
    fn html_dir(&self) -> &'static str;
    /// `Quest.getNpcStringId()`: the `NpcString` block naming the quest on
    /// the chooser's buttons. Only The Zero Hour (146) overrides it.
    fn npc_string_id(&self) -> i32 {
        dispatch::quest_name_npc_string_id(self.id())
    }
    /// NPCs this quest can be started at (`addStartNpc`).
    fn start_npcs(&self) -> &[i32];
    /// NPCs whose quest window lists this quest (`addTalkId`).
    fn talk_npcs(&self) -> &[i32];
    /// Monsters whose death notifies this quest (`addKillId`).
    fn kill_npcs(&self) -> &[i32] {
        &[]
    }
    /// Monsters whose taking damage notifies this quest (`addAttackId`).
    fn attack_npcs(&self) -> &[i32] {
        &[]
    }
    /// NPCs whose (re)spawn notifies this quest (`addSpawnId`).
    fn spawn_npcs(&self) -> &[i32] {
        &[]
    }
    /// NPCs that notify this quest when a player enters their aggro range
    /// (`addAggroRangeEnterId`).
    /// `addNpcHateId`: NPCs whose aggro scan asks [`Self::on_npc_hate`]
    /// before it hates a player.
    fn npc_hate_npcs(&self) -> &[i32] {
        &[]
    }
    /// `addSummonSpawnId`: servitors whose arrival fires
    /// [`Self::on_summon_spawn`].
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

    /// NPCs that watch for creatures entering their sight (`addCreatureSeeId`;
    /// Java's `CreatureSeeTaskManager` scans once per second over the
    /// template's aggro range and fires once per newly-seen creature).
    fn creature_see_npcs(&self) -> &[i32] {
        &[]
    }
    /// NPCs whose chat window this script *replaces* (`addFirstTalkId`).
    /// Java's `NpcAction`: when an NPC carries an `ON_NPC_FIRST_TALK`
    /// listener, clicking it fires [`QuestScript::on_first_talk`] **instead
    /// of** `Npc.showChatWindow` — the default `data/html/default/<id>.htm`
    /// is never consulted for that NPC.
    fn first_talk_npcs(&self) -> &[i32] {
        &[]
    }
    /// Utility scripts (id ≤ 0) opting in to run `on_talk` from the bare
    /// `Quest` (quest-window) bypass — the `ai/others` behaviors whose talk
    /// *is* the behavior (`TeleportWithCharm`). Deliberate deviation: this
    /// Mobius build's chooser short-circuits utility scripts out
    /// (`getId() > 0 && … && onTalk(...)`), leaving them unreachable even
    /// though the dist htmls point their buttons at the bare `Quest`
    /// bypass.
    fn bare_talk(&self) -> bool {
        false
    }
    /// Items removed from the inventory when the quest exits
    /// (`registerQuestItems`).
    fn quest_items(&self) -> &[i32] {
        &[]
    }
    /// The `addCondMinLevel`-family gate: the html shown instead of
    /// `on_talk` while the player can't take the quest, `None` when
    /// eligible (Java `getStartConditionHtml`).
    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.refusal(self.start_rules())
    }
    /// The start conditions as rows, for the default `start_condition_html`.
    fn start_rules(&self) -> &[StartRule] {
        &[]
    }
    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        // Left out, both the hook and the rows, the npc would only ever say that
        // there is no quest.
        debug_assert!(
            !self.talk_pages().is_empty(),
            "{}: nothing to say",
            self.name()
        );
        ctx.talk_and_do(self.talk_pages(), self.talk_steps())
    }
    /// The answers of the quest's NPCs as rows, for the default `on_talk`.
    fn talk_pages(&self) -> &[TalkPage] {
        &[]
    }
    /// What the default `on_talk` does as it shows some of them.
    fn talk_steps(&self) -> &[TalkSteps] {
        &[]
    }
    /// `onFirstTalk` — the whole chat window for a [`first_talk_npcs`] NPC.
    /// Returning `None` sends nothing (Java's null return, used by scripts
    /// that already pushed their own packet).
    ///
    /// [`first_talk_npcs`]: QuestScript::first_talk_npcs
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let _ = ctx;
        None
    }
    /// HTML-button events (`Quest <Name> <event>` bypasses) and quest-timer
    /// names (Java routes both through `onEvent`; timers arrive via
    /// [`QuestScript::on_timer`] here for the trait's clarity).
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        ctx.press(self.buttons(), event)
    }
    /// The buttons as rows, for the default `on_event`.
    fn buttons(&self) -> &[Button] {
        &[]
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    /// A registered monster took damage from a player (`onAttack`). Fired
    /// per damage application, including the killing blow (before
    /// `on_kill`).
    fn on_attack(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    /// A registered NPC (re)spawned (`onSpawn`). **No player is involved**:
    /// `ctx.player`/`ctx.client_id` are 0 and the player-touching ctx
    /// methods must not be called.
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    /// What the script's timers do, for the default [`on_timer`] and
    /// [`on_timer_event`]: enough for timers that do one thing each.
    ///
    /// [`on_timer`]: Self::on_timer
    /// [`on_timer_event`]: Self::on_timer_event
    fn timer_actions(&self) -> &[TimerAction] {
        &[]
    }
    fn on_timer(&self, ctx: &mut QuestCtx, name: &str) {
        ctx.run_timer_action(self.timer_actions(), name);
    }
    /// `onTimerEvent(event, params, npc, player)` — a `timers` holder
    /// fired. `ctx.npc` / `ctx.player` are the holder's, either may be 0.
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        ctx.run_timer_action(self.timer_actions(), event);
    }
    /// The traps whose going off fires `on_trap_triggered`
    /// (`addTrapActionId`).
    fn trap_npcs(&self) -> &[i32] {
        &[]
    }
    /// `onTrapAction(trap, trigger, TRAP_TRIGGERED)`: `ctx.npc` is the trap.
    fn on_trap_triggered(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    /// NPCs whose scripted movement ending fires `on_move_finished`
    /// (`addMoveFinishedId`).
    fn move_finished_npcs(&self) -> &[i32] {
        &[]
    }
    /// `onMoveFinished(npc)` — the NPC arrived at its move-to destination.
    /// No player is involved.
    fn on_move_finished(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    /// NPCs whose every stop on a walking route fires `on_node_arrived`
    /// (`addNodeArrivedId`).
    fn node_arrived_npcs(&self) -> &[i32] {
        &[]
    }
    /// `onNodeArrived(npc)` — the NPC reached a node of its walking route. No
    /// player is involved.
    fn on_node_arrived(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    /// NPCs whose walking route ending fires `on_route_finished`
    /// (`addRouteFinishedId`).
    fn route_finished_npcs(&self) -> &[i32] {
        &[]
    }
    /// `onRouteFinished(npc)` — the NPC reached the last node of a
    /// non-repeating walking route. No player is involved.
    fn on_route_finished(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    /// NPCs carrying an `ON_NPC_MENU_SELECT` listener: a `menu_select?ask=…
    /// &reply=…` bypass (an `<fstring>` row, a `menu_select` button) on their
    /// page fires `on_menu_select`.
    fn menu_select_npcs(&self) -> &[i32] {
        &[]
    }
    /// `OnNpcMenuSelect(talker, npc, ask, reply)`.
    fn on_menu_select(&self, ctx: &mut QuestCtx, ask: i32, reply: i32) {
        let _ = (ctx, ask, reply);
    }
    /// Zones whose entry fires `on_enter_zone` (`addEnterZoneId`).
    fn enter_zone_ids(&self) -> &[i32] {
        &[]
    }
    /// Zones whose exit fires `on_exit_zone` (`addExitZoneId`).
    fn exit_zone_ids(&self) -> &[i32] {
        &[]
    }
    /// Whether this script's zone hooks also hear NPCs (summons, monsters),
    /// as Java's do for any creature. Off by default: most zone scripts were
    /// written against players, and NPC zone revalidation runs only for the
    /// zones of scripts that ask for it.
    fn zone_hears_npcs(&self) -> bool {
        false
    }
    /// `onEnterZone(creature, zone)`. `ctx.player` is the creature when it is
    /// a player, else 0; `ctx.npc` is 0.
    fn on_enter_zone(&self, ctx: &mut QuestCtx, creature: i32, zone_id: i32) {
        let _ = (ctx, creature, zone_id);
    }
    /// `onExitZone(creature, zone)`, same context as [`Self::on_enter_zone`].
    fn on_exit_zone(&self, ctx: &mut QuestCtx, creature: i32, zone_id: i32) {
        let _ = (ctx, creature, zone_id);
    }
    /// NPCs carrying an `ON_CREATURE_DEATH` listener (`@RegisterType(NPC)`).
    fn creature_death_npcs(&self) -> &[i32] {
        &[]
    }
    /// `OnCreatureDeath` on one of [`Self::creature_death_npcs`] — fired
    /// whatever killed it. `ctx.npc` is the dead NPC, `ctx.player` the killer
    /// when that is a player, else 0.
    fn on_creature_death(&self, ctx: &mut QuestCtx, killer: i32) {
        let _ = (ctx, killer);
    }
    /// NPCs carrying `ON_CREATURE_DAMAGE_RECEIVED` / `ON_CREATURE_ATTACKED`
    /// listeners (`@RegisterType(NPC)`).
    fn damage_received_npcs(&self) -> &[i32] {
        &[]
    }
    /// A hit on one of [`Self::damage_received_npcs`], from
    /// `Creature.reduceCurrentHp`, whoever struck. `ctx.npc` is the victim,
    /// `ctx.player` the attacker when that is a player, else 0. `Some` is the
    /// listener's `DamageReturn`.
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
            // A thousandfold of it still has to fit.
            let damage = damage.min(1_000_000.0).to_i32();
            boss_threat::on_boss_damage(ctx.world, npc, player, damage, !skill);
        }
        None
    }
    /// The boss picks its victims by the threat table: the default
    /// `on_damage_received` writes every player's hit in it.
    fn keeps_threat(&self) -> bool {
        false
    }
    /// `InstanceScript.onEnter(player, instance, firstEnter)` for the instance
    /// templates of [`Self::instance_templates`]. `ctx.player` is the player
    /// coming in.
    fn on_instance_enter(&self, ctx: &mut QuestCtx, instance_id: i32, first_enter: bool) {
        let _ = (ctx, instance_id, first_enter);
    }
    /// `InstanceScript.onInstanceLeave(player, instance)` for the same
    /// templates: `ctx.player` has just been sent out.
    fn on_instance_leave(&self, ctx: &mut QuestCtx, instance_id: i32) {
        let _ = (ctx, instance_id);
    }
    /// The instance templates whose `onEnter` and `onInstanceLeave` this
    /// script handles.
    fn instance_templates(&self) -> &[i32] {
        &[]
    }
    /// A registered NPC witnessed `skill_id` being cast (`onSkillSee`).
    /// `ctx.npc` is the witnessing NPC and `ctx.player` the caster.
    /// `onAggroRangeEnter` — a player walked into this monster's aggro
    /// range and the scan just noticed them (first hate seeded).
    /// `onNpcHate(mob, player, isSummon)`: whether the NPC's aggro scan may
    /// hate the in-context player. `false` skips them this scan.
    fn on_npc_hate(&self, ctx: &mut QuestCtx) -> bool {
        let _ = ctx;
        true
    }

    /// `onSummonSpawn(summon)`: the in-context NPC is the summon, the player
    /// its owner.
    fn on_summon_spawn(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }

    fn on_aggro_range_enter(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }

    /// `onSpellFinished` — this NPC finished casting `skill_id` (fires at
    /// Java's `EVT_FINISH_CASTING`, after the cast bar completes).
    fn on_spell_finished(&self, ctx: &mut QuestCtx, skill_id: i32) {
        let _ = (ctx, skill_id);
    }

    /// `onSkillSee(npc, caster, skill, targets, isSummon)`: a player within
    /// 1000 of this NPC finished casting `skill_id` at `skill_level` at
    /// `targets`.
    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32, skill_level: i32, targets: &[i32]) {
        let _ = (ctx, skill_id, skill_level, targets);
    }

    /// `onCreatureSee` — `creature` (a player or another NPC) entered this
    /// NPC's sight for the first time since spawn. `ctx.player` carries the
    /// creature when it is a player, else 0.
    fn on_creature_see(&self, ctx: &mut QuestCtx, creature: i32) {
        let _ = (ctx, creature);
    }
    /// Whether this script subscribes to the `GLOBAL_PLAYERS` event stream
    /// (Java's `@RegisterEvent` login / tutorial-mark / item-pickup
    /// listeners). Opt-in so the enter-world path only builds a ctx for
    /// scripts that care.
    fn handles_global_events(&self) -> bool {
        false
    }
    /// Whether this script listens to `ON_OLYMPIAD_MATCH_RESULT` (Java's
    /// `addOlympiadMatchFinishId`).
    fn handles_olympiad_results(&self) -> bool {
        false
    }
    /// `onOlympiadMatchFinish(winner, looser, type)`, once per participant
    /// with a client: the winner first, then the loser. `None` is a tie.
    fn on_olympiad_match_result(&self, ctx: &mut QuestCtx, won: Option<bool>) {
        let _ = (ctx, won);
    }
    /// Whether this script listens to `ON_CEREMONY_OF_CHAOS_MATCH_RESULT`.
    fn handles_ceremony_results(&self) -> bool {
        false
    }
    /// `onCeremonyOfChaosMatchResult`, for everyone who fought to the end.
    fn on_ceremony_match_result(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    /// `ON_PLAYER_LOGIN` — fired at the end of the enter-world burst.
    /// `ctx.npc` is 0.
    fn on_login(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    /// `ON_PLAYER_PRESS_TUTORIAL_MARK` — the player clicked a shown tutorial
    /// question mark. The mark-id namespace is global across scripts.
    fn on_tutorial_mark(&self, ctx: &mut QuestCtx, mark_id: i32) {
        let _ = (ctx, mark_id);
    }
    /// `ON_PLAYER_ITEM_PICKUP` — the player picked `item_id` up off the
    /// ground. `ctx.npc` is 0.
    fn on_item_pickup(&self, ctx: &mut QuestCtx, item_id: i32) {
        let _ = (ctx, item_id);
    }
    /// `ON_ITEM_ENCHANT_ADD`, `ON_PLAYER_AUGMENT`, `ON_ITEM_SOUL_CRYSTAL_ADD`
    /// and `ON_ITEM_ATTRIBUTE_ADD`: the player has made an `item_id` of theirs
    /// better in one of the four ways. `ctx.npc` is 0.
    fn on_item_improved(&self, ctx: &mut QuestCtx, item_id: i32) {
        let _ = (ctx, item_id);
    }
    /// `ON_ITEM_CREATE` on an item template: the player has made `item_id`.
    /// Fired for the ids in [`Self::item_create_items`]: by alchemy at every
    /// craft, and at the end of the tick for any other new instance that
    /// reaches the player (Java `ItemManager.createItem`, async).
    fn on_item_create(&self, ctx: &mut QuestCtx, item_id: i32) {
        let _ = (ctx, item_id);
    }
    /// The item templates this script's `ON_ITEM_CREATE` listener is on.
    fn item_create_items(&self) -> &[i32] {
        &[]
    }
    /// `ON_PLAYER_ITEM_ADD` on an item template: `item_id` reached the
    /// player's inventory, by any path (a quest, a GM, a trade, a pickup).
    /// Java's `notifyEventAsync`: run at the end of the tick. `ctx.npc` is 0.
    fn on_item_add(&self, ctx: &mut QuestCtx, item_id: i32) {
        let _ = (ctx, item_id);
    }
    /// The item templates this script's `ON_PLAYER_ITEM_ADD` listener is on.
    fn item_add_items(&self) -> &[i32] {
        &[]
    }
    /// `ON_ATTACKABLE_KILL` on `GLOBAL_MONSTERS`: the player has killed a
    /// monster, whichever it is.
    fn on_monster_kill(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    /// `ON_PLAYER_SUMMON_AGATHION` / `ON_PLAYER_UNSUMMON_AGATHION`. `ctx.npc`
    /// is 0.
    fn on_agathion(&self, ctx: &mut QuestCtx, agathion_id: i32, summoned: bool) {
        let _ = (ctx, agathion_id, summoned);
    }
    /// `ON_PLAYER_CHAT` on the world channel: the player's line went out.
    /// `ctx.npc` is 0.
    fn on_world_chat(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    /// `ON_PLAYER_SOCIAL_ACTION`: the player has made the emote `action_id`.
    /// `ctx.npc` is 0.
    fn on_social_action(&self, ctx: &mut QuestCtx, action_id: i32) {
        let _ = (ctx, action_id);
    }
    /// `ON_PLAYER_ABILITY_POINTS_CHANGED`: the player has spent some.
    /// `ctx.npc` is 0.
    fn on_ability_points_changed(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    /// `ON_CASTLE_SIEGE_FINISH`, once for each player on the battlefield.
    /// `ctx.npc` is 0.
    fn on_castle_siege_finish(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    /// `ON_PLAYER_FISHING`: a cast that spent bait is over. `ctx.npc` is 0.
    fn on_fishing(&self, ctx: &mut QuestCtx, win: bool) {
        let _ = (ctx, win);
    }
    /// Items whose page opens this script's talk (`addItemTalkId`).
    fn item_talk_items(&self) -> &[i32] {
        &[]
    }
    /// `onItemTalk` — the script link on a registered item's page, pressed by
    /// a player holding it. `ctx.npc` is 0.
    fn on_item_talk(&self, ctx: &mut QuestCtx, item_id: i32) -> Option<String> {
        let _ = (ctx, item_id);
        None
    }
    /// `ON_PLAYER_LEVEL_CHANGED` (global): `old_level` → `ctx.player`'s
    /// current level.
    fn on_level_changed(&self, ctx: &mut QuestCtx, old_level: i32, new_level: i32) {
        let _ = (ctx, old_level, new_level);
    }
    /// `ON_PLAYER_CALL_TO_CHANGE_CLASS` (global): the player answered the call
    /// to awaken. `ctx.npc` is 0.
    fn on_call_to_change_class(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    /// `ON_PLAYER_CHANGE_TO_AWAKENED_CLASS` (global): the player accepted
    /// the awakening dialog. `ctx.npc` is 0.
    fn on_change_to_awakened_class(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    /// `Quest.onQuestAborted(player)`: the player abandoned the quest from
    /// the quest window, after it was exited.
    fn on_quest_aborted(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    /// `ON_PLAYER_BYPASS` (global): every `RequestBypassToServer` command,
    /// before it is routed. `ctx.npc` is 0.
    fn on_player_bypass(&self, ctx: &mut QuestCtx, command: &str) {
        let _ = (ctx, command);
    }
    /// `getNpcLogList(player)`: the quest window's kill counters, as
    /// `(id, is_npc_string, count)`. Sent after every kill of a registered
    /// monster while non-empty.
    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        let _ = ctx;
        Vec::new()
    }
}

/// Java `quest/QuestType`: how `exitQuest(QuestType)` finishes a quest, as
/// `OnPlayerQuestComplete` reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuestType {
    OneTime,
    Repeatable,
    /// Finished for today: the state stays `COMPLETED` until the next 06:30.
    Daily,
}

/// A script's NPC-registered hooks (`ListenerRegisterType.NPC`), each with the
/// Java `EventType` its listener carries.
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

/// Java's listener registration order for `//quest_info`: the script's
/// `EventType` names in the order its constructor registered them, when that
/// differs from the fixed order of [`npc_listeners`]. Looked up by the
/// script's `getPath()` + class name (the class name alone is not unique:
/// two `Herphah`s and two `Tarti`s), so a port script whose html directory
/// is not its Java package keeps the fixed order.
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
