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
pub struct QuestCtx<'w> {
    pub world: &'w mut World,
    pub client_id: u32,
    pub player: i32,
    /// 0 when there is none (some timers).
    pub npc: i32,
    /// 0 when there is none.
    pub npc_id: i32,
    pub(super) script: Arc<dyn QuestScript>,
    pub(super) attack_skill_id: Option<i32>,
    pub(super) attack_is_summon: bool,
    pub(super) attack_damage: f64,
    /// A probe of what a callback would answer: nothing it does may be
    /// observable.
    pub(super) simulated: bool,
    probed_anew: bool,
}

pub(crate) fn add_quest_exp_and_sp(world: &mut World, player: i32, exp: i64, sp: i64) {
    // Premium rates apply first, truncated before the server rate.
    let (mut exp, mut sp) = (exp, sp);
    if world.cfg.premium.enabled
        && crate::game_loop::admin::premium::has_premium_status(world, player)
    {
        exp = (exp.to_f64() * world.cfg.premium.rate_quest_xp).to_i64();
        sp = i64::from((sp.to_f64() * world.cfg.premium.rate_quest_sp).to_i32());
    }
    let exp = (exp.to_f64() * world.cfg.rates.rate_quest_reward_xp).to_i64();
    let sp = i64::from((sp.to_f64() * world.cfg.rates.rate_quest_reward_sp).to_i32());
    // Quest rewards get no vitality bonus and spend none.
    crate::game_loop::death::add_exp_and_sp(world, player, exp.to_f64(), sp.to_f64(), false);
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

    pub(crate) fn outside_event(
        world: &'w mut World,
        client_id: u32,
        player: i32,
        script: Arc<dyn QuestScript>,
    ) -> Self {
        Self::new(world, client_id, player, 0, script)
    }

    /// A context that only finds out which page a script would answer with:
    /// every write, reward, packet and spawn is suppressed, so opening a quest
    /// window can't cost the player anything.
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

    pub(super) fn act<R>(&mut self, act: impl FnOnce(&mut Self) -> R) {
        if !self.simulated {
            act(self);
        }
    }

    /// `None` for a melee swing. Meaningful only inside
    /// [`QuestScript::on_attack`].
    pub fn attack_skill_id(&self) -> Option<i32> {
        self.attack_skill_id
    }

    /// Whether the servitor or pet struck (in `on_skill_see`: cast the skill).
    /// Meaningful only inside `on_attack`, `on_kill` and `on_skill_see`.
    pub fn attack_is_summon(&self) -> bool {
        self.attack_is_summon
    }

    /// Meaningful only inside [`QuestScript::on_attack`].
    pub fn attack_damage(&self) -> f64 {
        self.attack_damage
    }

    pub fn quest_id(&self) -> i32 {
        self.script.id()
    }

    pub fn quest_name(&self) -> &'static str {
        self.script.name()
    }

    fn qs(&self) -> Option<&QuestState> {
        self.world
            .objects
            .get_component::<Quests>(&self.player)?
            .0
            .get(self.script.name())
    }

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

    pub fn other_quest_cond(&self, quest_name: &str) -> i32 {
        self.world
            .objects
            .get_component::<Quests>(&self.player)
            .and_then(|q| q.0.get(quest_name))
            .map_or(0, data::model::quest::QuestState::cond)
    }

    pub fn other_quest_completed(&self, quest_name: &str) -> bool {
        self.world
            .objects
            .get_component::<Quests>(&self.player)
            .and_then(|q| q.0.get(quest_name))
            .is_some_and(|qs| qs.state == state::COMPLETED)
    }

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

    /// The page `there` while the quest is at `cond`, otherwise `elsewhere`.
    pub fn cond_page(&self, cond: i32, there: &str, elsewhere: &str) -> String {
        let page = if self.is_cond(cond) { there } else { elsewhere };
        page.to_string()
    }

    pub fn get_var(&self, var: &str) -> Option<String> {
        self.qs()?.vars.get(var).cloned()
    }

    pub fn has_qs(&self) -> bool {
        self.qs().is_some()
    }

    pub fn ensure_qs(&mut self) {
        self.with_qs_mut(|_| ());
    }

    pub fn no_quest_html(&self) -> String {
        no_quest_html(self.world, self.player)
    }

    pub fn get_int(&self, var: &str) -> i32 {
        self.qs().map_or(0, |qs| qs.get_int(var))
    }

    fn with_qs_mut<R>(&mut self, f: impl FnOnce(&mut QuestState) -> R) -> R {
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
        if !self.simulated && self.script.id() > 0 {
            self.send_npc_log_list();
        }
    }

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

    pub fn unset(&mut self, var: &str) {
        self.with_qs_mut(|qs| qs.vars.remove(var));
    }

    /// The same state sends nothing. A probe does see the CREATED state it
    /// sets, or a reset daily quest would be missing from the NPC's list.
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

    pub fn start_quest(&mut self) {
        if self.simulated || !self.is_created() {
            return;
        }
        self.set_var(COND_VAR, "1");
        self.set_state(state::STARTED);
        self.play_sound(quest_sounds::ACCEPT);
        if self.script.id() > 0 {
            self.send_npc_log_list();
        }
    }

    /// The finish sound plays even for a quest that was not under way.
    pub fn exit_quest(&mut self, repeatable: bool, play_exit_quest: bool) {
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
    /// everyone, and experience and SP only up to `last_level`.
    pub fn finish_paying(&mut self, adena: i64, (exp, sp): (i64, i64), last_level: i32) {
        self.give_adena(adena, true);
        if self.player_level() <= last_level {
            self.add_exp_and_sp(exp, sp);
        }
        self.exit_quest(false, true);
    }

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

    pub fn set_restart_time(&mut self) {
        if self.simulated {
            return;
        }
        self.set_var(
            data::model::quest::RESTART_VAR,
            next_daily_restart(commons::util::now_millis()).to_string(),
        );
    }

    pub fn is_now_available(&self) -> bool {
        self.qs()
            .is_some_and(|qs| qs.is_now_available(commons::util::now_millis()))
    }

    pub(super) fn send(&self, pkt: Vec<u8>) {
        if self.simulated {
            return;
        }
        send_to_client(self.world, self.client_id, pkt);
    }

    pub fn send_npc_log(&self, log: &[(i32, bool, i32)]) {
        self.send(network::server_packets::ex_quest_npc_log_list(
            self.script.id(),
            log,
        ));
    }

    pub fn send_npc_log_list(&mut self) {
        if !self.has_qs() {
            return;
        }
        let script = self.script.clone();
        let log = script.npc_log_list(self);
        self.send_npc_log(&log);
    }

    pub fn send_quest_list(&self) {
        let Some(quests) = self.world.objects.get_component::<Quests>(&self.player) else {
            return;
        };
        let pkt = ew::quest_list(quests, |name| self.world.quests.quest_id(name));
        self.send(pkt);
    }
}

/// The next 06:30 UTC after `now`.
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
