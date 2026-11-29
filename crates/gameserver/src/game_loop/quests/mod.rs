//! The quest engine — the Rust counterpart of Java's script framework
//! (`Quest`/`AbstractScript` dispatch, the `QuestLink` bypass handler,
//! `QuestManager`). Scripts are compiled-in trait objects (see
//! `crate::scripts`) registered once at boot in a [`QuestRegistry`]; the
//! per-player progress they mutate is the `Quests` component
//! (`model/quest.rs`), mirrored row-per-var to `character_quests`.
//!
//! Borrow shape: the registry lives behind `World.quests: Arc<…>` (the
//! `World.geo` pattern) — entry points clone the script handle out of it,
//! then build a [`QuestCtx`] around `&mut World` and hand that to the
//! script. Scripts are stateless; all state flows through the ctx.

/// One compiled-in script (Java: a `Quest` subclass). Implementations are
/// stateless — everything they touch goes through the [`QuestCtx`]. `id() >
/// 0` = a real quest (QuestList/quest window/DB rows); `id() <= 0` = a
/// utility script (dialog-only, e.g. `ClanMaster`).
pub trait QuestScript: Send + Sync {
    fn id(&self) -> i32;
    /// Registry/DB/bypass key (Java: the class simple name).
    fn name(&self) -> &'static str;
    /// Directory under `data/scripts/` holding this script's htmls
    /// (Java `Quest.getPath()`).
    fn html_dir(&self) -> &'static str;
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
    /// Servitors and pets whose summoning notifies this quest
    /// (`addSummonSpawnId`).
    fn summon_spawn_npcs(&self) -> &[i32] {
        &[]
    }
    /// NPCs whose decay or deletion notifies this quest (`addDespawnId`).
    fn despawn_npcs(&self) -> &[i32] {
        &[]
    }
    /// NPCs that notify this quest when a player enters their aggro range
    /// (`addAggroRangeEnterId`).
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
    /// *is* the behavior (TeleportWithCharm). Deliberate deviation: this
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
        let _ = ctx;
        None
    }
    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String>;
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
        let _ = (ctx, event);
        None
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
    /// A registered summon came out (`onSummonSpawn`): `ctx.npc` is the
    /// summon, `ctx.player` its owner.
    fn on_summon_spawn(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    /// A registered NPC is leaving the world (`onNpcDespawn`, from Java's
    /// `Npc.onDecay`: a corpse decaying or a `deleteMe`). No player is
    /// involved; the NPC is still readable.
    fn on_npc_despawn(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    fn on_timer(&self, ctx: &mut QuestCtx, name: &str) {
        let _ = (ctx, name);
    }
    /// `onTimerEvent(event, params, npc, player)` — a [`timers`] holder
    /// fired. `ctx.npc` / `ctx.player` are the holder's, either may be 0.
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let _ = (ctx, event);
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
    /// Zones whose entry fires `on_enter_zone` (`addEnterZoneId`).
    fn enter_zone_ids(&self) -> &[i32] {
        &[]
    }
    /// Zones by name whose entry fires `on_enter_zone`:
    /// `addEnterZoneId(ZoneManager.getZoneByName(name).getId())`, for the
    /// zones whose XML gives no id (their id is assigned at load).
    fn enter_zone_names(&self) -> &[&'static str] {
        &[]
    }
    /// Zones whose exit fires `on_exit_zone` (`addExitZoneId`).
    fn exit_zone_ids(&self) -> &[i32] {
        &[]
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
    /// Instance templates whose lifecycle reaches the `on_instance_*` hooks
    /// (`addInstanceCreatedId` / `EnterId` / `LeaveId` / `DestroyId`). A hook
    /// left at its default listens to nothing.
    fn instance_template_ids(&self) -> &[i32] {
        &[]
    }
    /// `onInstanceCreated(instance, player)`: `ctx.player` is the creator,
    /// 0 when there is none.
    fn on_instance_created(&self, ctx: &mut QuestCtx, instance_id: i32) {
        let _ = (ctx, instance_id);
    }
    /// `onInstanceEnter(player, instance)`: the player joined the instance
    /// world.
    fn on_instance_enter(&self, ctx: &mut QuestCtx, instance_id: i32) {
        let _ = (ctx, instance_id);
    }
    /// `onInstanceLeave(player, instance)`: the player left it (not on
    /// logout).
    fn on_instance_leave(&self, ctx: &mut QuestCtx, instance_id: i32) {
        let _ = (ctx, instance_id);
    }
    /// `onInstanceDestroy(instance)`, before anyone is ousted. No player.
    fn on_instance_destroy(&self, ctx: &mut QuestCtx, instance_id: i32) {
        let _ = (ctx, instance_id);
    }
    /// `setInstanceStatusChangeId`'s listener: `Instance.setStatus(status)`
    /// on one of [`Self::instance_template_ids`]. No player.
    fn on_instance_status_change(&self, ctx: &mut QuestCtx, instance_id: i32, status: i32) {
        let _ = (ctx, instance_id, status);
    }
    /// `Script.onLoad`, once at boot after the world's spawns. No player.
    fn on_load(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    /// The part of a grand-boss script's constructor that reads
    /// `GrandBossManager`: Java loads the boss table before the scripts, the
    /// port loads it from the DB after them, so it runs once the rows land.
    fn on_grand_bosses_loaded(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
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
    /// A registered NPC witnessed `skill_id` being cast (`onSkillSee`).
    /// `ctx.npc` is the witnessing NPC and `ctx.player` the caster.
    /// `onAggroRangeEnter` — a player walked into this monster's aggro
    /// range and the scan just noticed them (first hate seeded).
    fn on_aggro_range_enter(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }

    /// `onSpellFinished` — this NPC finished casting `skill_id` (fires at
    /// Java's `EVT_FINISH_CASTING`, after the cast bar completes).
    fn on_spell_finished(&self, ctx: &mut QuestCtx, skill_id: i32) {
        let _ = (ctx, skill_id);
    }

    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32) {
        let _ = (ctx, skill_id);
    }

    /// `onCreatureSee` — `creature` (a player or another NPC) entered this
    /// NPC's sight for the first time since spawn. `ctx.player` carries the
    /// creature when it is a player, else 0.
    fn on_creature_see(&self, ctx: &mut QuestCtx, creature: i32) {
        let _ = (ctx, creature);
    }
    /// Whether this script subscribes to the GLOBAL_PLAYERS event stream
    /// (Java's `@RegisterEvent` login / tutorial-mark / item-pickup
    /// listeners). Opt-in so the enter-world path only builds a ctx for
    /// scripts that care.
    fn handles_global_events(&self) -> bool {
        false
    }
    /// `ON_PLAYER_LOGIN` — fired at the end of the enter-world burst.
    /// `ctx.npc` is 0.
    fn on_login(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    /// `ON_CREATURE_TELEPORTED` for players (a `GLOBAL_PLAYERS` listener):
    /// the player has arrived where a teleport sent them.
    fn on_player_teleported(&self, ctx: &mut QuestCtx) {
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
    /// `ON_PLAYER_LEVEL_CHANGED` (global): `old_level` → `ctx.player`'s
    /// current level.
    fn on_level_changed(&self, ctx: &mut QuestCtx, old_level: i32, new_level: i32) {
        let _ = (ctx, old_level, new_level);
    }
    /// `ON_PLAYER_CHANGE_TO_AWAKENED_CLASS` (global): the player accepted
    /// the awakening dialog. `ctx.npc` is 0.
    fn on_change_to_awakened_class(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    /// `ON_PLAYER_BYPASS` (global): every `RequestBypassToServer` command,
    /// before it is routed. `ctx.npc` is 0.
    fn on_player_bypass(&self, ctx: &mut QuestCtx, command: &str) {
        let _ = (ctx, command);
    }
    /// `ON_PLAYER_QUEST_ACCEPT` (global): the player just started `quest_id`
    /// (`QuestState.startQuest`), any quest. `ctx.npc` is 0.
    fn on_quest_accept(&self, ctx: &mut QuestCtx, quest_id: i32) {
        let _ = (ctx, quest_id);
    }
    /// `ON_PLAYER_QUEST_COMPLETE` (global): the player just finished
    /// `quest_id` (`QuestState.exitQuest(repeatable, playExitQuest)`), any
    /// quest. `ctx.npc` is 0.
    fn on_quest_complete(&self, ctx: &mut QuestCtx, quest_id: i32) {
        let _ = (ctx, quest_id);
    }
    /// `ON_PLAYER_PROFESSION_CHANGE` (global): the player's class changed.
    /// `ctx.npc` is 0.
    fn on_profession_change(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    /// Items whose arrival in the inventory fires [`Self::on_item_add`]
    /// (`ON_PLAYER_ITEM_ADD` registered on the item template).
    fn item_add_ids(&self) -> &[i32] {
        &[]
    }
    /// `ON_PLAYER_ITEM_ADD`: one of [`Self::item_add_ids`] was added to the
    /// player's inventory. `ctx.npc` is 0.
    fn on_item_add(&self, ctx: &mut QuestCtx, item_id: i32) {
        let _ = (ctx, item_id);
    }
    /// `onQuestAborted(player)`: the quest window's cancel button dropped
    /// this quest (`RequestExQuestCancel`). `ctx.npc` is 0.
    fn on_quest_aborted(&self, ctx: &mut QuestCtx) {
        let _ = ctx;
    }
    /// `getNpcLogList(player)`: the quest window's kill counters, as
    /// `(id, is_npc_string, count)`. Sent after every kill of a registered
    /// monster while non-empty.
    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        let _ = ctx;
        Vec::new()
    }
    /// Java `instanceof Event`: the script is an event the `//event_*`
    /// commands and its `config.xml` schedule drive.
    fn is_event(&self) -> bool {
        false
    }
    /// `Event.eventStart(eventMaker)`. `ctx.player` is the GM who started it,
    /// 0 for a schedule firing; `ctx.npc` is 0.
    fn event_start(&self, ctx: &mut QuestCtx) -> bool {
        let _ = ctx;
        false
    }
    /// `Event.eventStop()`. `ctx.player` is the GM, 0 otherwise.
    fn event_stop(&self, ctx: &mut QuestCtx) -> bool {
        let _ = ctx;
        false
    }
    /// `Event.eventBypass(player, bypass)` — `//event_bypass <name> <bypass>`.
    fn event_bypass(&self, ctx: &mut QuestCtx, bypass: &str) -> bool {
        let _ = (ctx, bypass);
        false
    }
}

/// Java `quest/QuestType`: how a quest was finished, as
/// `OnPlayerQuestComplete` reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum QuestType {
    OneTime,
    Repeatable,
    /// Only `exitQuest(QuestType.DAILY)`, which no Essence script calls.
    Daily,
}

mod ctx;
mod ctx_ai;
mod ctx_instance;
mod ctx_items;
mod ctx_new_quest;
mod ctx_npc;
mod ctx_player;
mod ctx_ui;
pub(crate) mod dispatch;
pub(crate) mod new_quest;
mod registry;
mod render;
pub(crate) mod timers;

pub(crate) use ctx::{QuestCtx, add_quest_exp_and_sp};
pub(crate) use ctx_npc::add_spawn;
pub(crate) use dispatch::{
    handle_creature_see_sweep, handle_quest_timer, handle_request_quest_abort,
    handle_request_quest_list, handle_tutorial_bypass, notify_aggro_range_enter, notify_attack,
    notify_first_talk, notify_item_pickup, notify_kill, notify_login, notify_skill_see,
    notify_spawn, notify_spell_finished, notify_tutorial_mark, quest_link,
};
pub(crate) use registry::{QuestRegistry, echoed_page};
use render::{load_quest_html, no_quest_html, send_no_quest_html, show_result};
