//! The faction dailies whose missions are chosen in the npc's menu: Containment
//! of Contamination (841), Giant Evolution Control (843) and Building Up
//! Strength (846). The npc offers a small mission, and larger ones to those its
//! faction trusts more; a mission pays by its size, twice for an amity token.
//!
//! With three sizes cond 1 is the choice, 2..=4 the missions under way, 5..=7
//! the same missions done; with two sizes likewise.

use super::kills::KillLog;
use crate::game_loop::quests::tables::DONE_FOR_TODAY;
use crate::game_loop::quests::{QuestCtx, QuestType};
use data::enums::Faction;
use network::server_packets::quest_sounds;

const FACTION_AMITY_TOKEN: i32 = 48030;

/// What the pages of each mission size end in.
const TIERS: [&str; 3] = ["", "a", "b"];

/// One faction's missions, as its npc hands them out.
pub(in crate::scripts) struct SupplyMissions {
    pub faction: Faction,
    /// The pages are named `{pages}_NN.htm`.
    pub pages: &'static str,
    /// The pages of the offer behind plain links.
    pub offer: &'static [&'static str],
    /// The choice of missions, for a player who speaks to the npc again and
    /// from the menu.
    pub choice: [&'static str; 2],
    /// The trust each mission after the smallest one needs.
    pub larger_from: &'static [i32],
    /// Handed out with every mission. Java's `setCond(n)` there makes no
    /// sound; without a tool to hand out the step's sound plays.
    pub tool: Option<i32>,
    /// The basic, the intermediate and the advanced supply box.
    pub boxes: [i32; 3],
    /// Whether the box is drawn, the mission's own the likeliest.
    pub drawn: bool,
    /// What the smallest mission pays; the others two, three times that.
    pub exp: i64,
    pub sp: i64,
}

impl SupplyMissions {
    fn page(&self, number: &str, size: usize) -> String {
        format!("{}_{number}{}.htm", self.pages, TIERS[size])
    }

    /// How many sizes there are.
    fn sizes(&self) -> i32 {
        self.larger_from.len() as i32 + 1
    }

    /// The largest mission the npc trusts this player with.
    fn largest(&self, ctx: &QuestCtx) -> usize {
        let trust = ctx.faction_level(self.faction);
        self.larger_from.partition_point(|&from| trust >= from)
    }

    /// The choice of missions on page `number`, by what the player may take.
    fn missions(&self, ctx: &QuestCtx, number: &str) -> String {
        self.page(number, self.largest(ctx))
    }

    pub(in crate::scripts) fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        if event == "quest_accept" {
            ctx.accept_quest()?;
            return Some(self.missions(ctx, "05"));
        }
        let shown = |number: &&str| event == self.page(number, 0);
        self.offer.iter().any(shown).then(|| event.to_string())
    }

    pub(in crate::scripts) fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if let Some(answer) = ctx.done_today(DONE_FOR_TODAY) {
            return Some(answer);
        }
        let (cond, sizes) = (ctx.cond(), self.sizes());
        Some(if ctx.is_created() {
            self.page("01", 0)
        } else if !ctx.is_started() {
            ctx.no_quest_html()
        } else if cond == 1 {
            self.missions(ctx, self.choice[0])
        } else if (2..2 + sizes).contains(&cond) {
            self.page("11", cond as usize - 2)
        } else {
            let done = (cond - 2 - sizes).clamp(0, sizes - 1);
            self.page("12", done as usize)
        })
    }

    pub(in crate::scripts) fn on_menu_select(&self, ctx: &mut QuestCtx, ask: i32, reply: i32) {
        if ask != ctx.quest_id() || !ctx.has_qs() {
            return;
        }
        // The missions the npc lets this player choose from.
        let choosing = ctx.is_cond(1);
        let open = |first: i32| {
            let size = usize::try_from(reply - first).ok()?;
            (choosing && size <= self.largest(ctx)).then_some(size)
        };
        let page = match reply {
            1 if ctx.is_created() => self.page("03", 0),
            2 if ctx.is_created() => self.page("04", 0),
            10 if choosing => self.missions(ctx, self.choice[1]),
            11..=13 => match open(11) {
                Some(size) => self.page("09", size),
                None => return,
            },
            21..=23 => match open(21) {
                Some(size) => self.begin(ctx, size),
                None => return,
            },
            // Java pays at the cond alone, with no level check.
            3101 | 3102 | 3201 | 3202 | 3301 | 3302 => {
                let size = reply / 100 - 30;
                if size > self.sizes() || ctx.cond() != 1 + self.sizes() + size {
                    return;
                }
                self.pay(ctx, size, reply % 100 == 2)
            }
            _ => return,
        };
        ctx.show_html_file(&page);
    }

    fn begin(&self, ctx: &mut QuestCtx, size: usize) -> String {
        ctx.set_cond(2 + size as i32, self.tool.is_none());
        if let Some(tool) = self.tool {
            ctx.give_items(tool, 1);
        }
        self.page("10", size)
    }

    fn pay(&self, ctx: &mut QuestCtx, size: i32, doubled: bool) -> String {
        let tier = size as usize - 1;
        if doubled && !ctx.take_items(FACTION_AMITY_TOKEN, 1) {
            return self.page("14", tier);
        }
        ctx.exit_quest_type(QuestType::Daily, true);
        let [basic, intermediate, advanced] = self.boxes;
        let (own, second, last) = match size {
            1 => (basic, intermediate, advanced),
            2 => (intermediate, basic, advanced),
            _ => (advanced, intermediate, basic),
        };
        let prize = if !self.drawn || ctx.roll(100) <= 60 {
            own
        } else if ctx.roll(100) <= 70 {
            second
        } else {
            last
        };
        ctx.give_items(prize, 1);
        let times = size * if doubled { 2 } else { 1 };
        ctx.add_exp_and_sp(self.exp * i64::from(times), self.sp * i64::from(times));
        ctx.add_faction_points(self.faction, 100 * times);
        self.page("13", tier)
    }

    /// One more kill on the variable `var`; the smallest mission is done at
    /// `needed`, the next at twice that.
    pub(in crate::scripts) fn count(&self, ctx: &mut QuestCtx, var: &str, needed: i32) {
        let (cond, sizes) = (ctx.cond(), self.sizes());
        if !(2..2 + sizes).contains(&cond) {
            return;
        }
        let killed = ctx.get_int(var) + 1;
        ctx.set_var(var, killed.to_string());
        if killed >= (cond - 1) * needed {
            ctx.set_cond(cond + sizes, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    /// The count in `var` while a mission is under way.
    pub(in crate::scripts) fn log(&self, ctx: &QuestCtx, npc_string: i32, var: &str) -> KillLog {
        if !(2..2 + self.sizes()).contains(&ctx.cond()) {
            return Vec::new();
        }
        vec![(npc_string, true, ctx.get_int(var))]
    }
}
