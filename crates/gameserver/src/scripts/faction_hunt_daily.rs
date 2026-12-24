//! The logic shared by two daily faction hunts: "Captive Demons" (842, Sthor
//! and the Giant Trackers) and "Sayha's Energy" (932, Belas and the Unworldly
//! Visitors).
//!
//! The NPC offers a mission of two hundred kills, and one of four hundred to
//! a player the faction trusts enough. Cond 2 and 3 are the two missions
//! under way, cond 4 and 5 the same missions done. The reward is one of the
//! faction's three supply boxes, and experience and faction points in
//! proportion to the mission's size.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::network::server_packets::quest_sounds;

const KILLED: &str = "AncientGhosts";

/// What differs between the two quests.
pub(super) struct FactionHuntDaily {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    pub npc: i32,
    /// What every page name starts with: the NPC's id and a dash.
    pub page_prefix: &'static str,
    pub monsters: &'static [i32],
    pub min_level: i32,
    /// The quest that has to be completed first, if there is one.
    pub previous_quest: Option<&'static str>,
    pub faction: Faction,
    /// The faction level the quest starts from.
    pub start_trust: i32,
    /// The faction level that opens the four hundred kill mission.
    pub large_mission_trust: i32,
    pub basic_supply_box: i32,
    pub intermediate_supply_box: i32,
    pub advanced_supply_box: i32,
    /// The reward of the two hundred kill mission; the larger pays twice.
    pub exp: i64,
    pub sp: i64,
    /// The NpcString of the kill counter.
    pub kill_log: i32,
}

impl FactionHuntDaily {
    fn page(&self, suffix: &str) -> String {
        format!("{}{suffix}", self.page_prefix)
    }

    fn trust(&self, ctx: &QuestCtx) -> i32 {
        ctx.faction_level(self.faction)
    }

    fn missions(&self, ctx: &QuestCtx) -> String {
        if self.trust(ctx) < self.large_mission_trust {
            self.page("04.htm")
        } else {
            self.page("04a.htm")
        }
    }
}

impl QuestScript for FactionHuntDaily {
    fn id(&self) -> i32 {
        self.id
    }

    fn name(&self) -> &'static str {
        self.name
    }

    fn html_dir(&self) -> &'static str {
        self.html_dir
    }

    fn start_npcs(&self) -> &[i32] {
        std::slice::from_ref(&self.npc)
    }

    fn talk_npcs(&self) -> &[i32] {
        std::slice::from_ref(&self.npc)
    }

    fn kill_npcs(&self) -> &[i32] {
        self.monsters
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < self.min_level
            || self
                .previous_quest
                .is_some_and(|quest| !ctx.other_quest_completed(quest))
            || ctx.faction_level(self.faction) < self.start_trust)
            .then(|| self.page("00.htm"))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        // The page's name without the NPC's prefix, for the events that are
        // pages.
        match (event, event.strip_prefix(self.page_prefix)) {
            (_, Some("02.htm" | "03.htm" | "04.htm" | "04a.htm" | "06.html" | "06a.html")) => {}
            ("select_mission", _) => {
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                return Some(self.missions(ctx));
            }
            ("return", _) => {
                return Some(self.missions(ctx));
            }
            (_, Some("07.html")) if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
            }
            (_, Some("07a.html"))
                if ctx.is_cond(1) && self.trust(ctx) >= self.large_mission_trust =>
            {
                ctx.set_cond(3, true);
            }
            (_, Some("10.html")) if ctx.cond() > 3 => {
                if ctx.player_level() < self.min_level {
                    return Some(ctx.no_quest_level_reward_html());
                }
                let size = ctx.cond() - 3;
                let (rare, some, most) = match size {
                    1 => (
                        self.advanced_supply_box,
                        self.intermediate_supply_box,
                        self.basic_supply_box,
                    ),
                    _ => (
                        self.advanced_supply_box,
                        self.basic_supply_box,
                        self.intermediate_supply_box,
                    ),
                };
                let prize = match ctx.roll(100) {
                    ..2 => rare,
                    2..20 => some,
                    _ => most,
                };
                ctx.give_items(prize, 1);
                ctx.add_exp_and_sp(self.exp * i64::from(size), self.sp * i64::from(size));
                ctx.add_faction_points(self.faction, 100 * size);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some(ctx.already_completed_daily_html());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match ctx.cond() {
            _ if ctx.is_created() => self.page("01.htm"),
            1 if ctx.is_started() => self.missions(ctx),
            2 if ctx.is_started() => self.page("08.html"),
            3 if ctx.is_started() => self.page("08a.html"),
            _ if ctx.is_started() => self.page("09.html"),
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page)
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.retarget_random_party_member(-1, 3) {
            return;
        }
        let cond = ctx.cond();
        if !(2..=3).contains(&cond) {
            return;
        }
        let killed = ctx.get_int(KILLED) + 1;
        ctx.set_var(KILLED, killed.to_string());
        // Java plays the item sound for every one, and the step's on top
        // at the last.
        ctx.play_sound(quest_sounds::ITEMGET);
        if killed >= (cond - 1) * 200 {
            ctx.set_cond(cond + 2, true);
        }
        ctx.send_npc_log_list();
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if ctx.cond() < 2 {
            return Vec::new();
        }
        vec![(self.kill_log, true, ctx.get_int(KILLED))]
    }
}
