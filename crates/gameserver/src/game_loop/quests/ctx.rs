//! [`QuestCtx`] itself: construction, the `QuestState` reads and writes
//! (cond/var/state, start/exit), and the send primitives that respect the
//! simulated-probe rule.

use super::QuestScript;
use super::no_quest_html;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::npc::npc_id_of;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::social::Quests;
use data::model::quest;
use data::model::quest::COND_VAR;
use data::model::quest::FLAGS_VAR;
use data::model::quest::QuestState;
use data::model::quest::state;
use network::enter_world as ew;
use network::server_packets;
use network::server_packets::quest_sounds;
use std::sync::Arc;
/// Everything a script callback gets to work with: the world plus the
/// identities of the involved parties, with the `QuestState`/`AbstractScript`
/// primitive methods ported onto it.
pub struct QuestCtx<'w> {
    pub world: &'w mut World,
    pub client_id: u32,
    /// The player's object id (== char id).
    pub player: i32,
    /// Involved NPC's object id, 0 when there is none (some timers).
    pub npc: i32,
    /// Involved NPC's template id, 0 when there is none.
    pub npc_id: i32,
    pub(super) script: Arc<dyn QuestScript>,
    /// `onAttack` only: the skill that struck (Java's `Skill skill`), `None`
    /// for a melee swing. `None` in every other callback.
    pub(super) attack_skill_id: Option<i32>,
    /// `onAttack` only: whether the blow came from the player's servitor/pet
    /// (Java's `boolean isSummon`). `false` in every other callback.
    pub(super) attack_is_summon: bool,
    /// The damage of the blow `on_attack` is told of.
    pub(super) attack_damage: f64,
    /// Java's `QuestState.setSimulated` / `Player.setSimulatedTalking`: this
    /// context only *probes* what a callback would return — the quest-window
    /// filter runs `on_talk` purely to learn whether the quest has anything
    /// to say at this NPC — so nothing it does may be observable. See
    /// [`QuestCtx::new_simulated`].
    pub(super) simulated: bool,
    /// The probe of a finished daily quest whose reset is due has made it
    /// CREATED anew, for its own eyes only ([`QuestCtx::set_state`]).
    probed_anew: bool,
}

/// `AbstractScript.addExpAndSp` — quest XP/SP with the premium and server
/// reward rates, then the PA-point award the Java method closes with.
///
/// A free function so the rate arithmetic is reachable without a live script
/// `Arc`; [`QuestCtx::add_exp_and_sp`] is the thin wrapper quests call.
pub(crate) fn add_quest_exp_and_sp(world: &mut World, player: i32, exp: i64, sp: i64) {
    // `PremiumRateQuestXp`/`Sp` apply **first**, before the server rate — Java
    // multiplies `addExp` by the premium rate and only then by
    // `RATE_QUEST_REWARD_XP`. Both are 1 on this dist, so the ordering is
    // currently unobservable, but it is what decides the rounding.
    // `addExp *= …` / `addSp *= …` are narrowing compound assignments on a
    // `long` and an `int`: truncated before the server rate applies.
    let (mut exp, mut sp) = (exp, sp);
    if world.cfg.premium.enabled
        && crate::game_loop::admin::premium::has_premium_status(world, player)
    {
        exp = (exp.to_f64() * world.cfg.premium.rate_quest_xp).to_i64();
        sp = i64::from((sp.to_f64() * world.cfg.premium.rate_quest_sp).to_i32());
    }
    // `Stat.EXPSP_RATE` wraps both in Java, but no effect in this datapack
    // modifies it, so its value is the base passed in.
    let exp = (exp.to_f64() * world.cfg.rates.rate_quest_reward_xp).to_i64();
    let sp = i64::from((sp.to_f64() * world.cfg.rates.rate_quest_reward_sp).to_i32());
    // Java routes quest rewards through `Player.addExpAndSp(exp, sp)`, the
    // two-arg overload — `useBonuses = false`, so vitality neither boosts the
    // reward nor is spent on it.
    crate::game_loop::death::add_exp_and_sp(world, player, exp.to_f64(), sp.to_f64(), false);
    // `AbstractScript.addExpAndSp` closes with
    // `givePcCafePoint(player, addExp * RATE_QUEST_REWARD_XP)` — the premium-
    // and rate-multiplied value, which is exactly `exp` here.
    crate::game_loop::character::pc_cafe::give_point(world, player, exp.to_f64());
}

impl<'w> QuestCtx<'w> {
    pub(super) fn new(
        world: &'w mut World,
        client_id: u32,
        player: i32,
        npc: i32,
        script: Arc<dyn QuestScript>,
    ) -> Self {
        let npc_id = npc_id_of(world, npc).unwrap_or(0);
        Self {
            world,
            client_id,
            player,
            npc,
            npc_id,
            script,
            attack_skill_id: None,
            attack_is_summon: false,
            attack_damage: 0.0,
            simulated: false,
            probed_anew: false,
        }
    }

    /// A context outside any event, for the administrator's quest editor
    /// (`AdminShowQuests`) and the tests, which drive the `QuestState` API
    /// directly.
    pub(crate) fn outside_event(
        world: &'w mut World,
        client_id: u32,
        player: i32,
        script: Arc<dyn QuestScript>,
    ) -> Self {
        Self::new(world, client_id, player, 0, script)
    }

    /// `Quest.onTalk(npc, player, true)`: a context whose writes are all
    /// suppressed, used by the quest-window filter to see *which html* a
    /// script would answer with without actually talking to it.
    ///
    /// Java suppresses only the `QuestState` mutators (`_simulated` guards
    /// every setter, `exitQuest` included) and leaves `AbstractScript`'s
    /// `giveItems`/`takeItems`/`addExpAndSp` unguarded — which means merely
    /// *opening* Parina's quest window with all four elemental trinkets in
    /// hand strips them and awards the Bead of Season while `exitQuest` is
    /// swallowed, leaving the quest unfinishable. Deliberate deviation: the
    /// simulated context is inert here — items, XP, packets, spawns and
    /// teleports are all suppressed too, so a probe can never cost a player
    /// anything.
    pub(super) fn new_simulated(
        world: &'w mut World,
        client_id: u32,
        player: i32,
        npc: i32,
        script: Arc<dyn QuestScript>,
    ) -> Self {
        Self {
            simulated: true,
            ..Self::new(world, client_id, player, npc, script)
        }
    }

    /// Does something others can see, unless this is a probe.
    pub(super) fn act<R>(&mut self, act: impl FnOnce(&mut Self) -> R) {
        if !self.simulated {
            act(self);
        }
    }

    /// `onAttack` context: the skill that struck (Java's `Skill skill`) — `None`
    /// for a melee swing. Meaningful only inside [`QuestScript::on_attack`].
    pub fn attack_skill_id(&self) -> Option<i32> {
        self.attack_skill_id
    }

    /// `onAttack` context: whether the blow came from the player's servitor/pet
    /// (Java's `boolean isSummon`). Meaningful only inside
    /// [`QuestScript::on_attack`], `on_kill` and `on_skill_see` (whether the
    /// pet or servitor cast the skill seen).
    pub fn attack_is_summon(&self) -> bool {
        self.attack_is_summon
    }

    /// `onAttack` context: Java's `int damage`. Meaningful only inside
    /// [`QuestScript::on_attack`].
    pub fn attack_damage(&self) -> f64 {
        self.attack_damage
    }

    pub fn quest_id(&self) -> i32 {
        self.script.id()
    }

    pub fn quest_name(&self) -> &'static str {
        self.script.name()
    }

    // --- QuestState reads -------------------------------------------------

    fn qs(&self) -> Option<&QuestState> {
        self.world
            .objects
            .get_component::<Quests>(&self.player)?
            .0
            .get(self.script.name())
    }

    /// `State.CREATED` when the player has no `QuestState` yet — Java
    /// creates one lazily (`getQuestState(player, true)`); we only
    /// materialize it on the first write.
    pub fn state(&self) -> u8 {
        if self.probed_anew {
            return state::CREATED;
        }
        self.qs().map_or(state::CREATED, |qs| qs.state)
    }

    pub fn is_created(&self) -> bool {
        self.state() == state::CREATED
    }

    pub fn is_started(&self) -> bool {
        self.state() == state::STARTED
    }

    pub fn is_completed(&self) -> bool {
        self.state() == state::COMPLETED
    }

    pub fn cond(&self) -> i32 {
        self.qs().map_or(0, data::model::quest::QuestState::cond)
    }

    /// The `cond` of a *different* quest for this player (0 if that quest is
    /// not started or absent). The Formal Wear sub-quests (33-36) gate on
    /// `Q037_MakeFormalWear` having reached cond 6/7.
    pub fn other_quest_cond(&self, quest_name: &str) -> i32 {
        self.world
            .objects
            .get_component::<Quests>(&self.player)
            .and_then(|q| q.0.get(quest_name))
            .map_or(0, data::model::quest::QuestState::cond)
    }

    /// Whether a *different* quest is COMPLETED for this player. Q641 (Attack
    /// Sailren) only opens once `Q00126_TheNameOfEvil2` is finished.
    pub fn other_quest_completed(&self, quest_name: &str) -> bool {
        self.world
            .objects
            .get_component::<Quests>(&self.player)
            .and_then(|q| q.0.get(quest_name))
            .is_some_and(|qs| qs.state == state::COMPLETED)
    }

    /// Whether a *different* daily quest was finished since its last reset. A
    /// daily stays COMPLETED overnight, until it is next talked about.
    pub fn other_quest_done_today(&self, quest_name: &str) -> bool {
        self.world
            .objects
            .get_component::<Quests>(&self.player)
            .and_then(|q| q.0.get(quest_name))
            .is_some_and(|qs| {
                qs.state == state::COMPLETED && !qs.is_now_available(commons::util::now_millis())
            })
    }

    pub fn is_cond(&self, cond: i32) -> bool {
        self.cond() == cond
    }

    pub fn get_var(&self, var: &str) -> Option<String> {
        self.qs()?.vars.get(var).cloned()
    }

    /// Whether a `QuestState` exists at all — Java's `getQuestState(player,
    /// false) != null` guard (scripts use it to reject events for quests
    /// never talked about).
    pub fn has_qs(&self) -> bool {
        self.qs().is_some()
    }

    /// Java `getQuestState(player, true)`: materialize a CREATED state
    /// without persisting anything (rows only appear once vars are set).
    pub fn ensure_qs(&mut self) {
        self.with_qs_mut(|_| ());
    }

    /// `Quest.getNoQuestMsg` — for `addCondMaxLevel`-style gates whose
    /// "can't take it" html is the generic no-quest message.
    pub fn no_quest_html(&self) -> String {
        no_quest_html(self.world, self.player)
    }

    pub fn get_int(&self, var: &str) -> i32 {
        self.qs().map_or(0, |qs| qs.get_int(var))
    }

    // --- QuestState writes (each mirrors to the DB like Java) -------------

    fn with_qs_mut<R>(&mut self, f: impl FnOnce(&mut QuestState) -> R) -> R {
        // Java's `_simulated` early-returns out of every `QuestState` setter,
        // so the write lands nowhere and later reads still see the old value.
        // Running `f` against a throwaway clone reproduces that (and keeps the
        // return value the callers destructure).
        if self.simulated {
            let mut scratch = self.qs().cloned().unwrap_or_default();
            return f(&mut scratch);
        }
        let quests = self
            .world
            .objects
            .get_component_mut::<Quests>(&self.player)
            .expect("in-game player always carries Quests");
        f(quests.0.entry(self.script.name().to_string()).or_default())
    }

    /// `QuestState.set`: store the var (memory-first — it persists on the next
    /// flush, not per write); a `cond` write additionally runs the skipped-step
    /// flag bookkeeping and pushes `QuestList` + `ExShowQuestMark` (Java's
    /// private `setCond(cond, old)`), then the quest's NPC log list
    /// (`getQuest().sendNpcLogList`), which Java sends on every `cond` write,
    /// the same value again included (round 15).
    pub fn set_var(&mut self, var: &str, value: impl Into<String>) {
        let value: String = value.into();
        let old = self.with_qs_mut(|qs| qs.vars.insert(var.to_string(), value.clone()));
        if var != COND_VAR {
            return;
        }
        let old_cond: i32 = old.as_deref().and_then(|s| s.parse().ok()).unwrap_or(0);
        let new_cond: i32 = value.parse().unwrap_or(0);
        if new_cond != old_cond {
            self.cond_changed(new_cond, old_cond);
        }
        // A simulated probe started nothing, and a script without a quest id
        // has no log to show.
        if !self.simulated && self.script.id() > 0 {
            self.send_npc_log_list();
        }
    }

    /// Java's private `QuestState.setCond(cond, old)` for a changed `cond`.
    fn cond_changed(&mut self, new_cond: i32, old_cond: i32) {
        let stored = self
            .qs()
            .and_then(|qs| qs.vars.get(FLAGS_VAR).and_then(|v| v.parse::<i32>().ok()));
        let updated = quest::updated_cond_flags(new_cond, old_cond, stored);
        if updated != stored {
            match updated {
                Some(flags) => {
                    let s = flags.to_string();
                    self.with_qs_mut(|qs| qs.vars.insert(FLAGS_VAR.to_string(), s.clone()));
                }
                None => self.unset(FLAGS_VAR),
            }
        }
        self.send_quest_list();
        // Java: `!isCustomQuest() && cond > 0` — ExShowQuestMark carries
        // `getCond()`, which is still 0 while CREATED (the startQuest path).
        if self.script.id() > 0 && new_cond > 0 {
            let mark = server_packets::ex_show_quest_mark(self.script.id(), self.cond());
            self.send(mark);
        }
    }

    pub fn set_cond(&mut self, value: i32, play_quest_middle: bool) {
        if !self.is_started() {
            return;
        }
        self.set_var(COND_VAR, value.to_string());
        if play_quest_middle {
            self.play_sound(quest_sounds::MIDDLE);
        }
    }

    /// `QuestState.unset` — drop the var in memory (persists on the next flush).
    pub fn unset(&mut self, var: &str) {
        self.with_qs_mut(|qs| qs.vars.remove(var));
    }

    /// `QuestState.setState`: flip the state (memory-first; the `<state>` row is
    /// written on the next flush) + `QuestList`. The state it already has is
    /// no change and sends nothing (round 15).
    ///
    /// (J, fixed) A probe sees the quest it has made CREATED, where Java's
    /// `_simulated` swallows that as well: a daily quest was missing from the
    /// NPC's list after its reset when its page depends on the new state.
    pub fn set_state(&mut self, new_state: u8) {
        if self.simulated {
            self.probed_anew = new_state == state::CREATED;
            return;
        }
        let same = self.with_qs_mut(|qs| std::mem::replace(&mut qs.state, new_state) == new_state);
        if same {
            return;
        }
        self.send_quest_list();
    }

    /// `QuestState.startQuest`: cond 1, STARTED, accept sound, then the
    /// quest's NPC log list (`Quest.sendNpcLogList`). Only from CREATED, like
    /// Java.
    pub fn start_quest(&mut self) {
        // Java returns at once on a simulated talk (the ScriptLink probe).
        if self.simulated || !self.is_created() {
            return;
        }
        // The `cond` write sends the log list once already (with `getCond()`
        // still 0 while CREATED), and Java sends it again here.
        self.set_var(COND_VAR, "1");
        self.set_state(state::STARTED);
        self.play_sound(quest_sounds::ACCEPT);
        if self.script.id() > 0 {
            self.send_npc_log_list();
        }
    }

    /// `QuestState.exitQuest(repeatable, playExitQuest)`: destroy the
    /// registered quest items, drop the DB rows (all of them when
    /// repeatable, else all but `<state>`), then either forget the quest or
    /// mark it COMPLETED. The finish sound plays whether or not the quest was
    /// under way: Java's private `exitQuest` returns for a quest not started,
    /// and the public one sends the sound after it all the same (round 15).
    pub fn exit_quest(&mut self, repeatable: bool, play_exit_quest: bool) {
        // Java guards the whole of `QuestState.exitQuest` with `_simulated`,
        // registered quest items included.
        if self.simulated {
            return;
        }
        if !self.is_started() {
            if play_exit_quest {
                self.play_sound(quest_sounds::FINISH);
            }
            return;
        }
        let quest_items: Vec<i32> = self.script.quest_items().to_vec();
        for item_id in quest_items {
            self.take_items(item_id, -1);
        }
        // Memory-first: forgetting the quest (repeatable) or clearing its vars +
        // marking it COMPLETED (below) is done in memory; the flush reconciles
        // the `character_quests` rows — dropping all of them, or all but the
        // `<state>` row, exactly as Java's `DeleteQuest` did.
        if repeatable {
            if let Some(quests) = self.world.objects.get_component_mut::<Quests>(&self.player) {
                quests.0.remove(self.script.name());
            }
            self.send_quest_list();
        } else {
            self.with_qs_mut(|qs| qs.vars.clear());
            self.set_state(state::COMPLETED);
        }
        if play_exit_quest {
            self.play_sound(quest_sounds::FINISH);
        }
    }

    /// Ends a one-time quest that pays `adena` (at the server's rate) to
    /// everyone, and the experience and SP up to `last_level` only.
    pub fn finish_paying(&mut self, adena: i64, (exp, sp): (i64, i64), last_level: i32) {
        self.give_adena(adena, true);
        if self.player_level() <= last_level {
            self.add_exp_and_sp(exp, sp);
        }
        self.exit_quest(false, true);
    }

    /// `QuestState.exitQuest(QuestType, playExitQuest)`. `DAILY` exits as a
    /// non-repeatable quest and stamps the restart time. Every kind then
    /// raises `ON_PLAYER_QUEST_COMPLETE`, which only the quest daily mission
    /// listens to, and which only counts `DAILY`.
    pub fn exit_quest_type(&mut self, kind: super::QuestType, play_exit_quest: bool) {
        if self.simulated {
            return;
        }
        match kind {
            super::QuestType::Daily => {
                self.exit_quest(false, false);
                self.set_restart_time();
            }
            _ => self.exit_quest(kind == super::QuestType::Repeatable, false),
        }
        crate::game_loop::clans::mission::on_quest_complete(self.world, self.player, kind);
        if play_exit_quest {
            self.play_sound(quest_sounds::FINISH);
        }
    }

    /// `QuestState.setRestartTime`, with F116 fixed: the next 06:30 (UTC, as
    /// every server clock here). Java compared the hour alone, so a quest
    /// finished between 06:00 and 06:30 skipped that morning's reset.
    pub fn set_restart_time(&mut self) {
        if self.simulated {
            return;
        }
        self.set_var(
            data::model::quest::RESTART_VAR,
            next_daily_restart(commons::util::now_millis()).to_string(),
        );
    }

    /// `QuestState.isNowAvailable`.
    pub fn is_now_available(&self) -> bool {
        self.qs()
            .is_some_and(|qs| qs.is_now_available(commons::util::now_millis()))
    }

    pub(super) fn send(&self, pkt: Vec<u8>) {
        // A simulated probe must stay invisible to the client: Java's
        // `_simulated` guards sit in front of the `QuestList` /
        // `ExShowQuestMark` / quest-sound sends for the same reason.
        if self.simulated {
            return;
        }
        send_to_client(self.world, self.client_id, pkt);
    }

    /// An `ExQuestNpcLogList` of this quest with `log` (`(id, is_npc_string,
    /// count)`), as a script builds by hand.
    pub fn send_npc_log(&self, log: &[(i32, bool, i32)]) {
        self.send(network::server_packets::ex_quest_npc_log_list(
            self.script.id(),
            log,
        ));
    }

    /// `Quest.sendNpcLogList(player)`: the quest's `getNpcLogList`, sent
    /// (even empty) while the player holds the quest.
    pub fn send_npc_log_list(&mut self) {
        if !self.has_qs() {
            return;
        }
        let script = self.script.clone();
        let log = script.npc_log_list(self);
        self.send_npc_log(&log);
    }

    /// Push a fresh `QuestList` (Java sends it after every state/cond
    /// change).
    pub fn send_quest_list(&self) {
        let Some(quests) = self.world.objects.get_component::<Quests>(&self.player) else {
            return;
        };
        let pkt = ew::quest_list(quests, |name| self.world.quests.quest_id(name));
        self.send(pkt);
    }
}

/// The next 06:30 after `now` (`QuestState.RESET_HOUR`/`RESET_MINUTES`).
fn next_daily_restart(now: i64) -> i64 {
    use crate::game_loop::time::{MILLIS_PER_DAY, MILLIS_PER_HOUR, MILLIS_PER_MINUTE};
    let reset = now - now.rem_euclid(MILLIS_PER_DAY) + 6 * MILLIS_PER_HOUR + 30 * MILLIS_PER_MINUTE;
    if reset <= now {
        reset + MILLIS_PER_DAY
    } else {
        reset
    }
}

#[cfg(test)]
mod restart_tests {
    use super::next_daily_restart;

    const DAY: i64 = 86_400_000;
    const MIN: i64 = 60_000;

    #[test]
    fn the_next_half_past_six() {
        let midnight = 20 * 365 * DAY;
        let today = midnight + 390 * MIN;
        assert_eq!(next_daily_restart(midnight + 360 * MIN), today, "06:00");
        assert_eq!(next_daily_restart(midnight + 389 * MIN), today, "06:29");
        assert_eq!(next_daily_restart(today), today + DAY, "06:30");
        assert_eq!(
            next_daily_restart(midnight + 23 * 60 * MIN),
            today + DAY,
            "23:00"
        );
    }
}
